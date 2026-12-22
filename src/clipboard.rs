//! Riwayat Clipboard di memori (maks. 20 teks/gambar), hanya di memori —
//! hilang saat aplikasi ditutup. Konten yang ditandai aplikasi privat (password
//! manager: "ExcludeClipboardContentFromMonitorProcessing" atau
//! "CanIncludeInClipboardHistory" = 0) tidak pernah disimpan.
//! Aturan daftar diport dari `clipboard.rs` legacy.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, HWND_MESSAGE,
    MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
};

/// Riwayat bersama antara thread listener dan UI.
static SHARED: OnceLock<Arc<Mutex<ClipboardHistory>>> = OnceLock::new();
/// Sinyal "ada item baru" agar UI me-render ulang.
static SIGNAL: OnceLock<Sender<u32>> = OnceLock::new();
/// Dipasang saat kita menulis clipboard sendiri agar tidak masuk dua kali.
static SELF_COPY: AtomicBool = AtomicBool::new(false);

pub const MAX_ITEMS: usize = 20;
pub const MAX_TEXT: usize = 20_000;
pub const MAX_IMAGE: usize = 32 * 1024 * 1024;
const PREVIEW_TEXT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipData {
    Text(String),
    /// DIB kemasan (BITMAPINFOHEADER + piksel) seperti dari CF_DIB.
    Image(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    pub id: u32,
    pub data: ClipData,
    /// Teks pendek atau data URL BMP pratinjau.
    pub preview: String,
    pub size: Option<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub id: u32,
    pub kind: &'static str,
    pub preview: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Debug, Default)]
pub struct ClipboardHistory {
    items: Vec<ClipItem>,
    next_id: u32,
}

impl ClipboardHistory {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.items
            .iter()
            .map(|item| Entry {
                id: item.id,
                kind: match item.data {
                    ClipData::Text(_) => "text",
                    ClipData::Image(_) => "image",
                },
                preview: item.preview.clone(),
                width: item.size.map(|s| s.0),
                height: item.size.map(|s| s.1),
            })
            .collect()
    }

    /// Simpan teks yang tidak kosong; teks sama yang tersalin lagi pindah ke
    /// atas. Mengembalikan `Some(id)` bila item ditambahkan/dipindah.
    pub fn add_text(&mut self, text: &str) -> Option<u32> {
        if text.trim().is_empty() {
            return None;
        }
        let text: String = text.chars().take(MAX_TEXT).collect();
        let preview: String = text.chars().take(PREVIEW_TEXT).collect();
        self.items
            .retain(|item| !matches!(&item.data, ClipData::Text(old) if old == &text));
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.items.insert(
            0,
            ClipItem {
                id,
                data: ClipData::Text(text),
                preview,
                size: None,
            },
        );
        self.items.truncate(MAX_ITEMS);
        Some(id)
    }

    /// Tambah gambar dengan pratinjau yang sudah dibuat pemanggil (BMP data
    /// URL). DIB yang sama tidak diduplikasi.
    pub fn add_image(
        &mut self,
        dib: Vec<u8>,
        preview: String,
        width: u32,
        height: u32,
    ) -> Option<u32> {
        if dib.is_empty() || dib.len() > MAX_IMAGE {
            return None;
        }
        self.items
            .retain(|item| !matches!(&item.data, ClipData::Image(old) if old == &dib));
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.items.insert(
            0,
            ClipItem {
                id,
                data: ClipData::Image(dib),
                preview,
                size: Some((width, height)),
            },
        );
        self.items.truncate(MAX_ITEMS);
        Some(id)
    }

    /// Ambil data untuk ditulis balik ke clipboard dan pindahkan item ke atas.
    pub fn copy(&mut self, id: u32) -> Option<ClipData> {
        let pos = self.items.iter().position(|item| item.id == id)?;
        let item = self.items.remove(pos);
        let data = item.data.clone();
        self.items.insert(0, item);
        Some(data)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Id item pada posisi daftar (0 = terbaru).
    pub fn id_at(&self, index: usize) -> Option<u32> {
        self.items.get(index).map(|item| item.id)
    }

    pub fn text(&self, id: u32) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| match &item.data {
                ClipData::Text(text) => Some(text.as_str()),
                ClipData::Image(_) => None,
            })
    }
}

/// BMP kecil (tetangga terdekat, sisi terpanjang paling banyak `max` px) dari
/// DIB 24/32-bit kemasan, plus ukuran aslinya. Format lain dilewati.
pub fn thumbnail(dib: &[u8], max: u32) -> Option<(Vec<u8>, u32, u32)> {
    if max == 0 {
        return None;
    }
    let u32_at = |o: usize| {
        dib.get(o..o + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    let header = u32_at(0)? as usize;
    let width = i32::from_le_bytes(dib.get(4..8)?.try_into().ok()?);
    let height = i32::from_le_bytes(dib.get(8..12)?.try_into().ok()?);
    let bpp = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?) as usize;
    let compression = u32_at(16)?;
    if width <= 0
        || height == 0
        || !(bpp == 24 || bpp == 32)
        || !(compression == 0 || compression == 3)
    {
        return None;
    }
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    // BI_BITFIELDS dengan header klasik 40 byte membawa 3 mask setelahnya.
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let pixels = header.checked_add(masks)?;
    let stride = (w.checked_mul(bpp / 8)?.checked_add(3)?) & !3;
    if dib.len() < pixels.checked_add(stride.checked_mul(h)?)? {
        return None;
    }
    let scale = (w.max(h) as f64 / max as f64).max(1.0);
    let tw = ((w as f64 / scale).round() as usize).max(1);
    let th = ((h as f64 / scale).round() as usize).max(1);
    let tstride = (tw * 3 + 3) & !3;
    let mut out = Vec::with_capacity(54 + tstride * th);
    let file_size = (54 + tstride * th) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(tw as i32).to_le_bytes());
    out.extend_from_slice(&(th as i32).to_le_bytes()); // bottom-up
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    let bottom_up = height > 0;
    for ty in 0..th {
        // Baris thumbnail ditulis bottom-up; ambil baris sumber yang cocok.
        let from_top = th - 1 - ty;
        let sy_top = (((from_top as f64 + 0.5) * scale) as usize).min(h - 1);
        let row = if bottom_up { h - 1 - sy_top } else { sy_top };
        for tx in 0..tw {
            let sx = (((tx as f64 + 0.5) * scale) as usize).min(w - 1);
            let o = pixels + row * stride + sx * bpp / 8;
            out.extend_from_slice(&dib[o..o + 3]);
        }
        out.extend(std::iter::repeat(0).take(tstride - tw * 3));
    }
    Some((out, w as u32, h as u32))
}

/// Aturan penolakan clipboard privat versi Windows.
/// `history_value`: isi format `CanIncludeInClipboardHistory` bila ada.
pub fn is_private(
    exclude_from_monitor: bool,
    viewer_ignore: bool,
    history_value: Option<u32>,
) -> bool {
    exclude_from_monitor || viewer_ignore || history_value.is_some_and(|value| value == 0)
}

/// Mulai listener clipboard di thread terpisah (jendela message-only, legacy
/// `start()`). Mengembalikan riwayat yang dibagikan dengan UI dan penerima
/// sinyal bertanda id setiap kali ada item baru.
pub fn spawn_worker() -> (Arc<Mutex<ClipboardHistory>>, Receiver<u32>) {
    let history = Arc::new(Mutex::new(ClipboardHistory::new()));
    let (tx, rx) = mpsc::channel();
    let _ = SHARED.set(Arc::clone(&history));
    let _ = SIGNAL.set(tx);
    std::thread::spawn(|| unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("GhynaRustClipboard");
        RegisterClassW(&WNDCLASSW {
            style: Default::default(),
            lpfnWndProc: Some(proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: Default::default(),
            hCursor: Default::default(),
            hbrBackground: Default::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class,
        });
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        if AddClipboardFormatListener(hwnd).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
    (history, rx)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if !SELF_COPY.swap(false, Ordering::Relaxed) {
            if let Some(data) = unsafe { read(hwnd) } {
                record(data);
            }
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Aplikasi menandai konten yang tak boleh disimpan (password, kode sekali
/// pakai); port langsung dari legacy `is_private()`.
unsafe fn marked_private() -> bool {
    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        let exclude_hit = IsClipboardFormatAvailable(exclude).is_ok();
        let ignore_hit = IsClipboardFormatAvailable(ignore).is_ok();
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        let history_value = if IsClipboardFormatAvailable(history).is_ok() {
            GetClipboardData(history).ok().map(|handle| {
                let p = GlobalLock(HGLOBAL(handle.0)) as *const u32;
                if p.is_null() {
                    // Legacy: data kosong dianggap diizinkan.
                    Some(1)
                } else {
                    let value = *p;
                    let _ = GlobalUnlock(HGLOBAL(handle.0));
                    Some(value)
                }
            })
        } else {
            None
        };
        is_private(exclude_hit, ignore_hit, history_value)
    }
}

/// Baca isi clipboard (teks lalu DIB) lewat jendela listener; aplikasi lain
/// mungkin memegang clipboard sesaat, jadi dicoba 10× dengan jeda 30 ms.
unsafe fn read(hwnd: HWND) -> Option<ClipData> {
    unsafe {
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(Some(hwnd)).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened {
            return None;
        }
        let data = (|| {
            if marked_private() {
                return None;
            }
            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
                let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
                let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
                if p.is_null() {
                    return None;
                }
                let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                let _ = GlobalUnlock(HGLOBAL(h.0));
                return (!text.trim().is_empty())
                    .then(|| ClipData::Text(text.chars().take(MAX_TEXT).collect()));
            }
            if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
                let h = GetClipboardData(CF_DIB.0 as u32).ok()?;
                let size = GlobalSize(HGLOBAL(h.0));
                let p = GlobalLock(HGLOBAL(h.0)) as *const u8;
                if p.is_null() || size == 0 || size > MAX_IMAGE {
                    let _ = GlobalUnlock(HGLOBAL(h.0));
                    return None;
                }
                let bytes = std::slice::from_raw_parts(p, size).to_vec();
                let _ = GlobalUnlock(HGLOBAL(h.0));
                return Some(ClipData::Image(bytes));
            }
            None
        })();
        let _ = CloseClipboard();
        data
    }
}

/// Simpan ke riwayat bersama dan beri tahu UI (preview gambar = BMP thumbnail
/// base64, seperti legacy `add()`).
fn record(data: ClipData) {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let mut history = shared.lock().unwrap();
    let id = match data {
        ClipData::Text(text) => history.add_text(&text),
        ClipData::Image(dib) => {
            let Some((bmp, width, height)) = thumbnail(&dib, 72) else {
                return;
            };
            let preview = format!("data:image/bmp;base64,{}", STANDARD.encode(bmp));
            history.add_image(dib, preview, width, height)
        }
    };
    drop(history);
    if let Some(id) = id {
        if let Some(signal) = SIGNAL.get() {
            let _ = signal.send(id);
        }
    }
}

/// Tulis item kembali ke clipboard (legacy `clipboard_copy` bagian write).
/// `SELF_COPY` dipasang agar perubahan ini tidak masuk riwayat dua kali.
pub fn write(data: &ClipData) -> bool {
    unsafe {
        let (format, bytes): (u32, Vec<u8>) = match data {
            ClipData::Text(text) => (
                CF_UNICODETEXT.0 as u32,
                text.encode_utf16()
                    .chain([0])
                    .flat_map(|u| u.to_le_bytes())
                    .collect(),
            ),
            ClipData::Image(dib) => (CF_DIB.0 as u32, dib.clone()),
        };
        let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
            return false;
        };
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(mem);
        if OpenClipboard(None).is_err() {
            return false;
        }
        SELF_COPY.store(true, Ordering::Relaxed);
        let _ = EmptyClipboard();
        let ok = SetClipboardData(format, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        if !ok {
            SELF_COPY.store(false, Ordering::Relaxed);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_duplicate_moves_to_top_and_gets_new_id() {
        let mut h = ClipboardHistory::new();
        let a = h.add_text("halo").unwrap();
        let b = h.add_text("dunia").unwrap();
        let a2 = h.add_text("halo").unwrap();
        assert_ne!(a, a2);
        assert_eq!(
            h.entries()
                .iter()
                .map(|e| e.preview.as_str())
                .collect::<Vec<_>>(),
            ["halo", "dunia"]
        );
        assert_eq!(h.copy(b), Some(ClipData::Text("dunia".into())));
        assert_eq!(h.entries().first().unwrap().id, b);
    }

    #[test]
    fn blank_text_is_ignored_and_long_text_is_capped() {
        let mut h = ClipboardHistory::new();
        assert_eq!(h.add_text(" \n\t"), None);
        let long = "é".repeat(MAX_TEXT + 50);
        h.add_text(&long).unwrap();
        assert_eq!(h.text(1).unwrap().chars().count(), MAX_TEXT);
        assert_eq!(h.entries()[0].preview.chars().count(), PREVIEW_TEXT);
    }

    #[test]
    fn only_twenty_most_recent_items_are_kept() {
        let mut h = ClipboardHistory::new();
        for i in 0..25 {
            h.add_text(&format!("item {i}")).unwrap();
        }
        assert_eq!(h.len(), MAX_ITEMS);
        assert_eq!(h.entries()[0].preview, "item 24");
        assert_eq!(h.entries()[19].preview, "item 5");
    }

    #[test]
    fn image_keeps_dimensions_and_deduplicates_identical_dib() {
        let mut h = ClipboardHistory::new();
        let first = h
            .add_image(vec![1, 2, 3], "data:image/bmp;base64,AA==".into(), 4, 3)
            .unwrap();
        h.add_image(vec![4, 5], "data:image/bmp;base64,BB==".into(), 2, 2)
            .unwrap();
        h.add_image(vec![1, 2, 3], "data:image/bmp;base64,AA==".into(), 4, 3)
            .unwrap();
        assert_eq!(h.len(), 2);
        let top = &h.entries()[0];
        assert_eq!(
            (top.id, top.kind, top.width, top.height),
            (3, "image", Some(4), Some(3))
        );
        assert_ne!(first, top.id);
        assert_eq!(h.add_image(vec![], String::new(), 0, 0), None);
        assert_eq!(
            h.add_image(vec![1; MAX_IMAGE + 1], String::new(), 1, 1),
            None
        );
    }

    #[test]
    fn copy_missing_returns_none_and_clear_empties() {
        let mut h = ClipboardHistory::new();
        h.add_text("x").unwrap();
        assert_eq!(h.copy(99), None);
        h.clear();
        assert!(h.is_empty());
    }

    fn dib(w: i32, h: i32, px: [u8; 3]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&32u16.to_le_bytes());
        d.extend_from_slice(&[0; 24]);
        for _ in 0..(w * h.abs()) {
            d.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        d
    }

    #[test]
    fn thumbnail_keeps_aspect_and_colour() {
        let (bmp, w, h) = thumbnail(&dib(1280, 720, [10, 20, 30]), 72).unwrap();
        assert_eq!((w, h), (1280, 720));
        assert_eq!(&bmp[0..2], b"BM");
        let tw = i32::from_le_bytes(bmp[18..22].try_into().unwrap());
        let th = i32::from_le_bytes(bmp[22..26].try_into().unwrap());
        assert_eq!((tw, th), (72, 41));
        assert_eq!(&bmp[54..57], &[10, 20, 30]);
        assert_eq!(
            bmp.len() as u32,
            u32::from_le_bytes(bmp[2..6].try_into().unwrap())
        );
    }

    #[test]
    fn thumbnail_rejects_unsupported_or_truncated_dib() {
        let mut d = dib(8, 8, [1, 2, 3]);
        let mut bpp16 = d.clone();
        bpp16[14..16].copy_from_slice(&16u16.to_le_bytes());
        assert!(thumbnail(&bpp16, 32).is_none());
        d.truncate(d.len() - 1);
        assert!(thumbnail(&d, 32).is_none());
        assert!(thumbnail(&dib(8, 8, [1, 2, 3]), 0).is_none());
    }

    #[test]
    fn privacy_flags_are_respected() {
        assert!(!is_private(false, false, None));
        assert!(!is_private(false, false, Some(1)));
        assert!(is_private(true, false, None));
        assert!(is_private(false, true, None));
        assert!(is_private(false, false, Some(0)));
    }
}
