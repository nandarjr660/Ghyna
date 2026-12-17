//! Riwayat Clipboard di memori (maks. 20 teks/gambar).
//!
//! Bagian Windows (listener, konversi DIB, penulisan balik) ditambahkan
//! terpisah; aturan daftar di sini diport dari `clipboard.rs` lama dan tidak
//! pernah menyimpan data ke disk.

use serde::Serialize;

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

/// Aturan penolakan clipboard privat versi Windows.
/// `history_value`: isi format `CanIncludeInClipboardHistory` bila ada.
pub fn is_private(
    exclude_from_monitor: bool,
    viewer_ignore: bool,
    history_value: Option<u32>,
) -> bool {
    exclude_from_monitor || viewer_ignore || history_value.is_some_and(|value| value == 0)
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

    #[test]
    fn privacy_flags_are_respected() {
        assert!(!is_private(false, false, None));
        assert!(!is_private(false, false, Some(1)));
        assert!(is_private(true, false, None));
        assert!(is_private(false, true, None));
        assert!(is_private(false, false, Some(0)));
    }
}
