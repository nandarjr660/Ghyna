# Audit Paritas Ghyna 1.1.15 → GhynaRust

Dokumen ini adalah baseline verifikasi migrasi penuh. Status hanya boleh berubah setelah build CI hijau dan pemeriksaan visual/interaksi nyata.

## Batas

- Source kebenaran: `_research/ghyna-legacy`, commit `46f1a0a`.
- Runtime target: Win32 + Direct2D/DirectWrite/D3D11/WIC, tanpa WebView2/Tauri/Svelte/JS.
- Tidak membaca atau mengubah data legacy tanpa permintaan eksplisit.
- Data aktif: `%LOCALAPPDATA%\GhynaRust`; tidak memublikasikan `latest.json` lama.

## Status lapisan saat ini

| Area | Implementasi backend/model | Implementasi UI/interaksi | Status |
|---|---|---|---|
| Shell notch/rest/clock | Sebagian power/weather/time | Native | Sebagian |
| Mata/idle/charging | Sebagian blink/gaze/sleep | Native | Sebagian |
| Halaman Clock/Todo/Water/Pomodoro/Shelf/Notif | Sebagian model dan data | Native | Sebagian |
| Clipboard | Listener + history + write | Tab Shelf + klik baris | Verifikasi awal |
| GSMTC media | Worker, posisi, kontrol, cover | Player/Island native awal + kontrol | Sebagian |
| LRCLIB lirik | Parser/fetch/cache/thread native | Baris lirik aktif pada Player; split/mini-lirik belum | Sebagian |
| Notifikasi Windows | Listener/polling/payload | Halaman Notif + Peek live native awal | Sebagian |
| Audio/volume/mic/output | Belum native full | Belum Island/Peek | Belum |
| Kalender ICS/meeting | Parser/model | Belum view lengkap/peek | Belum |
| Pomodoro detail | State/chime/reminder | Klik dasar/halaman dasar | Sebagian |
| Shelf | Store/add/remove/GC | Tab/list dasar | Sebagian |
| Settings 460×640 | Model/data | Jendela native belum | Belum |
| Downloads/bridge | Belum native full | Belum Island/Peek | Belum |
| Calls | Belum native full | Belum Island/Mute | Belum |
| Mirror kamera | Belum native | Belum | Belum |
| Tray/autostart | Belum native full | Belum | Belum |
| Tuck/fullscreen | Sebagian shell | Belum UIA watcher lengkap | Belum |
| Hover/pin/click-through | Sebagian hover/click-through | Panjang tekan/pin luar belum lengkap | Belum |
| Wheel/drag/typing | Sebagian hotkey | Scroll/drag OLE/field belum lengkap | Belum |
| Screenshot/shortcuts | Sebagian shortcut model | Belum watcher/aksi penuh | Belum |
| Updater | Tidak dipakai | Tidak dipasang | Belum ditentukan |

## Batch implementasi berikut

1. Player, lirik split/mini-lirik, cover, kontrol dan island media.
2. Peek notifikasi/status/download/meeting/weather/timer/water/todo beserta TTL dan queue.
3. Interaksi Todo form/edit, Shelf drag/drop/clear/clipboard clear, hover/press, settings window.
4. Kalender + meeting, tray/autostart, sistem/audio/camera/mic in-use, calls/downloads/bridge.
5. Tuck/fullscreen, mirror, wheel/pin/typing/drag, screenshot, shortcut, watchdog.
6. Matrik screenshot DPI 100/125/150/200%, perilaku, installer dan release.

## Kriteria tertutup

Sebuah area tidak boleh ditandai selesai hanya karena modul Rust atau unit test ada. Area ditutup bila:

- build CI hijau;
- komponen tampil pada state/ukuran legacy yang benar;
- interaksi legacy berfungsi;
- TTL/state/event/timeouts benar;
- screenshot/capture menunjukkan paritas.
