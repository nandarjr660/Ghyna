# Rencana Port Native Ghyna Lama

Dokumen kerja untuk memindahkan seluruh UI dan perilaku Ghyna lama ke aplikasi native Rust (`GhynaRust`). Kontrak visual final tetap di `docs/design.md`; dokumen ini mengatur urutan kerja dan batas perubahan.

## 1. Sumber kebenaran

- Referensi read-only: `D:\Projek\NusaSetup\_research\ghyna-legacy`, commit `46f1a0a8096b27343667f63d594883ace93c91fd`, versi aplikasi `1.1.15`.
- Yang dipertahankan: tampilan, ukuran, warna, tipografi, animasi, teks, tata letak, interaksi, fitur, dan perilaku Ghyna lama.
- Yang diganti: seluruh lapisan UI/web (Svelte, CSS, HTML, WebView2/Tauri) menjadi Win32 + Direct2D + DirectComposition + DirectWrite + WIC.
- Backend Rust lama dipisahkan dari Tauri lalu dipakai ulang sebagai service native dengan event bus internal.
- Atribusi Notchy by RamantyaDS tetap dicantumkan.
- Source, instalasi, dan data Ghyna lama tidak diubah. Tidak ada migrasi data otomatis.

## 2. Batas yang tidak boleh dilanggar

- `GhynaRust` tetap memakai executable, folder instalasi, dan folder data sendiri (`%LOCALAPPDATA%\GhynaRust` sebagai usulan).
- Tidak memublikasikan `latest.json`, signature, atau aset rilis Ghyna lama.
- Data pribadi tidak dikirim ke luar; lirik hanya ke LRCLIB, cuaca hanya BMKG, kalender hanya URL yang diisi pengguna; tidak ada analytics/login/cloud.
- Clipboard tetap di memori dan melewati item dari password manager.
- Screenshot verifikasi hanya crop area notch.

## 3. Arsitektur target

- **Platform**: Win32 window topmost transparan, DirectComposition surface, D2D/DWrite, WIC untuk gambar, DWM untuk shadow bila sesuai dengan tampilan lama.
- **State**: satu store aplikasi + event bus (`peek`, `media`, `power`, `call`, `download`, `clipboard`, `in-use`, `notch-hover`, dll) tanpa Tauri.
- **Renderer**: scene graph ringan dengan kotak layout, teks, ikon, gambar, clip, transform, opacity, gradient/shadow/glow yang diperlukan untuk paritas visual.
- **UI toolkit**: tombol, toggle, slider, field teks (caret, selection, IME, clipboard), list/scroll, drag/drop, context menu, tooltip, fokus keyboard, dan UIA.
- **Service native**:
  - storage/settings JSON per-user;
  - media GSMTC + cover + lyric LRCLIB;
  - sistem: power, brightness, keyboard layout/Caps Lock, jaringan, kamera/mikrofon in-use, screenshot;
  - audio: volume, mic mute, output switch, metering;
  - notifikasi Windows: listener + registry/database untuk payload dan aktivasi;
  - panggilan, unduhan browser/extension bridge, clipboard listener;
  - Shelf drop target OLE + Share UI;
  - tray, autostart, tuck/fullscreen watcher UIA, hover/click-through/typing, drag windows.
- **Windows**: jendela notch dan jendela Settings terpisah; window holder transparan boleh tetap besar (900×200 logis) sedangkan siluet notch berubah ukuran.
- **Updater**: tidak memakai endpoint/plugin lama. Mekanisme pembaruan final ditentukan terpisah.

## 4. Peta modul lama ke service native

| Modul lama | Tanggung jawab yang dipertahankan |
|---|---|
| `lib.rs` | state global, tray, command/event, hover, eyes, click-through, typing, UIA tuck watcher, logging, watchdog flag |
| `settings.rs` | `settings.json`, lokasi, fetch kalender, jendela Settings |
| `store.rs` | JSON `todo`/`water`/`shelf`, file Shelf, GC, buka path |
| `media.rs` | GSMTC, kontrol playback, cover lookup, fetch lirik LRCLIB |
| `audio.rs` | endpoint default, volume, mic mute, output list/switch, metering |
| `system.rs` | power/battery, brightness, Caps Lock, bahasa, jaringan, kamera/mic in-use, screenshot watcher |
| `notifications.rs` | listener/polling notifikasi, payload toast, filter aplikasi, aktivasi klik, buka DND settings |
| `downloads.rs` | watcher partial download + riwayat Chromium |
| `bridge.rs` + `extension/` | HTTP lokal 127.0.0.1:47823 untuk progress unduhan ekstensi |
| `calls.rs` | deteksi panggilan dari sesi mikrofon |
| `clipboard.rs` | riwayat 20 item di memori, thumbnail gambar, filter password manager |
| `shelf_drop.rs` | drop target OLE, salin file temp/URL ke `Shelf`, event drag |
| `share.rs` | Windows Share UI untuk file Shelf |
| `shortcuts.rs` | aksi lock/sleep/screenshot/downloads/open dan link web |
| `health.rs` | heartbeat; di native diganti watchdog internal |
| `update.rs` | tidak dipakai apa adanya; menunggu keputusan mekanisme update baru |

## 5. Tahapan

### P0 — Kontrak dan baseline
- Petakan semua halaman, overlay, Settings, token, ukuran, state, event, dan aset.
- Tulis ulang `docs/design.md` sebagai kontrak port 1:1 UI lama.
- Tetapkan daftar fitur wajib dan kriteria paritas.

### P1 — Renderer dan shell native lama
- Ganti prototipe Bara dengan geometri, warna, tipografi, bayangan/glass, ears, dan motion Ghyna lama.
- Implementasikan state shell: `rest`, `tucked`, `island`, `charging`, `peek`, `shot`, `notify`, `clock`, `player`, `lyrics`, `mirror`, halaman 400×132.
- Idle: jam 6 detik → mata aktif → tidur 30 detik; blink, gaze, near, wink, sleep, waving, charging eyes, hairline/rim.
- Event loop 60 Hz untuk animasi; hemat saat idle.

### P2 — Primitif UI dan input
- Layout, teks multi-gaya, ikon SVG yang dirender native, image decoding/caching, clip, opacity.
- Hover/press/focus, klik, wheel, drag, long-press, klik luar, pin, typing/focus.
- Field teks dengan caret, selection, clipboard, IME; scroll/kinetic list; slider; kalender.
- UIA/aksesibilitas untuk kontrol interaktif.

### P3 — Service inti
- Port `settings/store`, `media/lyrics`, `audio`, `system`.
- Port `clipboard`, `downloads/bridge`, `calls`, `notifications`.
- Port `shelf_drop/share/shortcuts`, tray, autostart, tuck watcher, logging.
- Port unit test lama dan tambah test untuk modul baru.

### P4 — Shell overlays dan halaman
- Urutan: clock/idle → Island split (musik, lirik, timer, panggilan, unduhan, aktivitas samping) → Peek semua jenis → Notifikasi → Player/lirik → Mirror → halaman Now/Notif/Todo/Water/Pomodoro/Shelf/Clipboard → Settings → Preview.
- Port teks dan perilaku apa adanya; ukuran font lama dipertahankan kecuali disepakati berubah.

### P5 — Paritas dan pelepasan
- Bandingkan screenshot lama vs native pada 100/125/150/200% dan semua state.
- Verifikasi klik-tembus, tuck/fullscreen, tray, autostart, data tidak saling sentuh, installer NSIS, dan CI.
- Uji performa idle/animasi; perbarui README; siapkan installer `GhynaRust`.

## 6. Keputusan yang masih terbuka

- Folder data `GhynaRust`: tetap terpisah, atau nanti membaca data lama atas permintaan eksplisit pengguna.
- Pembaruan aplikasi: mekanisme baru tanpa `latest.json` lama.
- Pin dan halaman Shortcuts: tersedia di source lama walaupun tersembunyi/dihapus dari navigasi; ikuti perilaku UI final yang disepakati saat port.
- Font sistem: UI lama memakai stack SF Pro/Segoe UI dan SF Mono/Cascadia Mono; tentukan fallback final yang tersedia di Windows tanpa mengubah tampilan.
