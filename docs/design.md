# GhynaRust — Kontrak Desain Port Native Ghyna Lama

> **Status: kontrak port 1:1, menggantikan draf "Bara".**
> Pengguna memutuskan GhynaRust adalah migrasi penuh Ghyna lama (versi `1.1.15`) ke Rust native: Win32, Direct2D, DirectComposition, DirectWrite, dan WIC. Tidak ada Tauri, WebView2, HTML, CSS, Svelte, atau JavaScript di runtime. Tampilan, ukuran, warna, font, teks, animasi, interaksi, dan seluruh fitur Ghyna lama dipertahankan; ini bukan redesain.
>
> Referensi kebenaran: `D:\Projek\NusaSetup\_research\ghyna-legacy`, commit `46f1a0a8096b27343667f63d594883ace93c91fd`, versi aplikasi `1.1.15` (source `src/`, `src-tauri/`, `ghyna.md`). Bila catatan historis `ghyna.md` berbeda dari source, source aktual yang dipakai. Rencana tahapan ada di `docs/port-plan.md`.

---

## 1. Batas kerja, atribusi, dan data

- Executable dan installer tetap `GhynaRust`; folder data native memakai `%LOCALAPPDATA%\GhynaRust` (usulan, terpisah dari data lama).
- Instalasi lama (`%LOCALAPPDATA%\Ghyna`), data lama (`%APPDATA%\Ghyna`: `settings.json`, `todo.json`, `water.json`, `shelf.json`, `Shelf/`, `ghyna.log`), repo privat `Ghyna-legacy`, dan backup tidak diubah. Tidak ada migrasi data otomatis.
- Jangan memublikasikan `latest.json`, signature, atau aset rilis Ghyna lama. Mekanisme updater baru belum ditetapkan; updater Tauri lama tidak diport apa adanya.
- Data pribadi tidak keluar tanpa seizin pengguna. Jaringan hanya untuk fitur yang sudah ada: LRCLIB (lirik), iTunes Search (cover), BMKG (cuaca), Open-Meteo geocoding (pencarian kota), URL kalender milik pengguna, dan bridge unduhan lokal. Tanpa akun, login, cloud, analytics.
- Clipboard hanya di memori (20 item terakhir), melewati item penanda password manager.
- Teks dan atribusi "Ghyna fork dari Notchy by RamantyaDS" tetap dipertahankan.
- Foto/screenshot verifikasi hanya crop area notch; jangan mengekspos data pribadi.

---

## 2. Arsitektur native

| Lapisan | Implementasi target |
|---|---|
| Jendela | Win32 topmost transparan, DPI-aware per-monitor; jendela notch + jendela Settings terpisah + hidden message windows untuk hook/listener |
| Komposisi | DirectComposition surface + Direct2D/DirectWrite; DWM shadow bila diperlukan; siluet notch dirender native |
| Gambar | WIC untuk thumbnail/format gambar; decode sampul s.d. batas aman; cache |
| UI | Scene graph ringan, layout kotak, teks ber-style, ikon SVG-path native, clip, opacity, transform, gradient/glow/shadow sesuai tampilan lama |
| Input | Hover, press, long-press, klik luar, wheel, drag/drop OLE, field teks dengan caret/selection/clipboard/IME, fokus keyboard, UIA |
| State | Store aplikasi + event bus internal (turunan `peek`, `media`, `power`, `call`, `download`, `clipboard`, `in-use`, `notch-hover`, dst.) tanpa Tauri |
| Service | Media/GSMTC, lirik, audio, sistem, notifikasi, clipboard, unduhan + bridge, panggilan, Shelf/drop/share, shortcuts, tray, autostart, tuck watcher, hover/typing/click-through |
| Pengganti web | AudioContext chime → sintesis nada native; `<video>` Mirror → capture kamera native; localStorage lirik → cache native; HTML/CSS animasi → animasi frame native |

Jendela notch logis saat lama adalah **900×200** transparan di tengah atas; hanya siluet notch yang berubah ukuran (lebar `--w`, tinggi `--h`, radius `--r`, kuping `--e`), dengan bayangan muat di dalam jendela.

---

## 3. Bahasa visual lama (Frost hijau)

### 3.1 Token warna (`app.css`)

| Token | Nilai |
|---|---|
| `background` | `#000` |
| `accent` | `#8fe6b4` |
| `accent-strong` | `#55d98d` |
| `accent-ink` | `#04130a` |
| `accent-soft` | `rgba(143,230,180,.14)` |
| `accent-line` | `rgba(143,230,180,.36)` |
| `info` | `#8fd8c4` |
| `warning` | `#f0b66e` |
| `danger` | `#f08080` |
| `text` | `#effaf3` |
| `muted` | `rgba(226,244,234,.46)` |
| `muted-strong` | `rgba(226,244,234,.68)` |
| `surface` | `#050b07` |
| `surface-solid` | `#050b07` |
| `surface-raised` | `#0c1710` |
| `line` | `rgba(190,240,210,.14)` |
| `edge-lit` | `rgba(255,255,255,.24)` |
| `glass-hi` | `rgba(255,255,255,.06)` |
| `scrim` | `rgba(6,9,11,.5)` |

Komentar lama menyebut "Coral", tetapi nilai generasi Frost final adalah palet hijau di atas. Mode `prefers-reduced-transparency` lama mengganti surface menjadi `#0b1012` / raised `#151d21`; mode `prefers-reduced-motion` mematikan transisi/animasi.

### 3.2 Tipografi

- UI: `-apple-system, BlinkMacSystemFont, "SF Pro Text", "Segoe UI", Arial, sans-serif`.
- Display/judul/angka besar: `"SF Pro Display", "Segoe UI", sans-serif`.
- Mono/angka tabular: `"SF Mono", "Cascadia Mono", "Cascadia Code", ui-monospace, monospace`; kelas `.num/.mono` memakai tabular nums dan tracking `-0.01em`.
- Repo lama tidak membundel font; ia memakai stack font sistem. Fraunces/Hanken yang dibundel di prototipe Bara bukan bagian kontrak tampilan lama.
- **Ukuran font lama dipertahankan apa adanya**, termasuk 8–10.5 px pada label kecil; lantai minimum 11 px dari desain Bara tidak berlaku untuk port 1:1 ini.

### 3.3 Radius, gerak, tekanan

- Radius: `xs 5`, `sm 6`, `md 8`, `lg 12`, `xl 26` px.
- Durasi gerak: `fast 110ms`, `ui 180ms`, `page 260ms`.
- Easing: `ease-out cubic-bezier(.22,1,.36,1)`, `ease-move cubic-bezier(.77,0,.175,1)`, `ease-snap cubic-bezier(.2,.9,.1,1)`.
- Tekan tombol global: `scale(.97)` + opacity `.9`, 110 ms ease-out (dimatikan pada reduced motion).

### 3.4 Material notch

- Root `.notch` menempel atas di tengah (`translateX(-50%)`), radius `0 0 r r`, latar utama:
  `radial-gradient(ellipse 120% 135% at 50% 100%, #226f36 0%, #000 82%)`.
- Varian latar: mode musik memakai tint sampul 72% dicampur hitam; charging `#164f78 → #000`; baterai lemah (16–20%) `#754313 → #000`; kritis (≤15%) `#761b1b → #000`.
- Bayangan tertutup: `0 2px 5px rgba(0,0,0,.32), 0 18px 40px -20px rgba(0,0,0,.95)`. Terbuka: `0 3px 8px rgba(0,0,0,.34), 0 26px 56px -22px #000`.
- **Kuping/cove cekung** (`--e`) di kiri dan kanan luar atas: kotak `e×e` dengan radial-gradient lingkaran yang menyisakan hairline `--line` lalu hitam, menyambung siluet notch ke tepi layar.
- Saat idle (hanya mode rest/mata), ada aksen tepi kiri/kanan/bawah berupa hairline kaca 1 px yang mengikuti warna mata: hijau normal `#42c763`, biru charging `#8fd0e8`, oranye 16–20% `#ff9f00`, merah ≤15% `#ff4d4d`. Aksen hilang saat halaman terbuka, player, charging, peek, atau tucked.
- Transisi ukuran dominant: lebar/tinggi `.62s cubic-bezier(.2,1.65,.3,1)` (sedikit overshoot); radius, `--e`, shadow `.48s ease-out`.
- Lapisan konten crossfade: keluar 140 ms `cubic-bezier(.23,1,.32,1)`, masuk 220 ms delay 20 ms.
- Drag file di atas notch menambah tinggi 2 px (132 → 134).

---

## 4. Ukuran dan state layar

### 4.1 Tabel `SIZES` (logis px)

| State | Lebar | Tinggi | Radius `r` | Cove `e` |
|---|---:|---:|---:|---:|
| `tucked` | lebar state tertutup saat ini (dasar 150) | 6 | 4 | 4 |
| `rest` | 150 | 30 | 14 | 10 |
| `island` | dinamis, maks 760 | 30 | 14 | 10 |
| `charging` | 200 | 30 | 14 | 10 |
| `peek` | 310 | 60 | 19 | 13 |
| `shot` (screenshot) | 360 | 96 | 24 | 16 |
| `notify` | 380 | 72 | 22 | 14 |
| `clock`, `player`, `pomodoro`, `water`, `todo`, `shelf`, `notif`, `mirror` | 400 | 132 | 30 | 21 |
| `lyrics` (split player + lirik) | 500 | 140 | 30 | 21 |
| `clock` + mini lirik | dinamis `min(760, max(400, smallLine.length*8+100))` | 132 | 30 | 21 |

- Saat `tucked`, hanya tinggi yang kolaps ke 6 px; lebar mengikuti ukuran tertutup normal.
- `island` width = `min(760, max(islandWidth(main, side) + islandDots, lebar mini-lirik bila ada))`. `islandDots` menambah 10 px untuk kamera in-use dan 10 px untuk mic in-use (kecuali saat ada panggilan).

### 4.2 Halaman

- `BASE_PAGES = [now, todo, water, pomodoro, shelf]`.
- Bila `notifHistory.length > 0`: `[now, notif, todo, water, pomodoro, shelf]` — tab Notif disisipkan tepat setelah Now.
- Halaman `water` dibuang dari daftar saat `waterEnabled = false`; halaman `now` adalah tampilan utama (clock/media/lyrics), bukan komponen halaman.
- Bila halaman aktif hilang, `pageName` kembali ke `now`.
- Label/judul UI tetap berbahasa Indonesia seperti source lama.

### 4.3 Prioritas view

Urutan evaluasi (pertama cocok menang):

1. `mirror` → layer Mirror (walaupun notch tertutup).
2. `scrollingVolume && peek.kind === 'volume'` → peek volume.
3. `paged = open && !clickable(peek)`:
   - bila halaman aktif `now` → `media ? (lyricsOn ? lyrics : player) : clock`;
   - selain itu → halaman (`todo`, `water`, `pomodoro`, `shelf`, `notif`).
4. `peek`: screenshot → `shot`; notification/meeting/download-done → `notify`; lainnya → `peek`.
5. `tucked && !download` → `tucked`.
6. Ada aktivitas berjalan (`call`, timer aktif, download, musik playing) → `island`.
7. `charging` → `charging`.
8. `rest` (jam kecil → mata).

`clickable(peek)` = kind `notification`, `screenshot`, `update`, `download-done`, `meeting`.

---

## 5. Idle: jam, mata, gelombang

- Urutan idle: `clock` → setelah **6 detik** menjadi `awake` (mata terbuka) → setelah **30 detik** tanpa aktivitas menjadi `sleep`.
- Musik yang sedang playing menunda tidur; aktivitas pengguna (gerak kursor/klik/scroll dari `idle_seconds` turun >0.35 dtk) membangunkan.
- `wake()` saat tidur: masuk `awake`, reset hitungan, lambaian tangan 2200 ms; dari `clock` langsung `awake`.
- Gerak mata (hanya `awake`):
  - pandang acak tiap 1.7–3.5 dtk ke salah satu 8 arah `[[-1,-.55],[-.65,.65],[0,-.7],[0,0],[.65,.65],[1,-.45],[-.55,0],[.55,0]]`;
  - `gazeTilt` bila `|y| > .5` dan acak > 0.55;
  - ikuti kursor bila `near > 0.35`, selain itu pakai arah pandang acak;
  - `--near = look[2]`;
  - kedip acak tiap 3.5–6.5 dtk selama 180 ms (semua stage);
  - wink acak 9–16 dtk selama 150 ms hanya saat `awake` dan tidak sedang kedip;
  - `blink` menutup mata; `sleep` menipiskan mata.
- Geometri/gerak mata (CSS lama): mata 8.4×12.4 px radius 50%, jarak 15 px, gradient default `#e3ffe6 → #42c763`, charging `#fff → #8fd0e8`, baterai 16–20% `#fff → #ff9f00`, ≤15% `#fff → #ff4d4d`; glow putih; geser `look.x*9`, `look.y*4`, skala `1 + near*.25`, transisi 0.22 dtk; mata tidur tinggi ±2.8 px opacity .58. Wajah senang saat charging muncul acak tiap 1.6–5.8 dtk.
- Rest layer: saat `clock`, tampil cuaca + suhu di kiri, persen baterai di kanan (bila tidak charging), dan jam/tanggal/agenda di tengah; saat bukan `clock`, hanya mata. Charging: persen di kiri, mata di tengah, ikon petir di kanan.
- Titik indikator kamera/mikrofon di kanan atas (7 px, glow; 4 px saat tucked) disembunyikan pada view island/clock/peek/shot/notify/mirror. Prioritas: titik kamera, lalu ikon mic-muted, lalu titik mic in-use.
- Jam memakai locale `id-ID`, format `HH:MM`. Tanggal dan hari juga `id-ID`. Baris agenda clock memilih tugas hari ini lebih dulu, lalu acara kalender; badge `+N` bila lebih dari satu; kosong: "Tidak ada tugas atau agenda hari ini".

---

## 6. Navigasi, hover, pin, ketik, scroll, drag

- Hover masuk (`notch-hover true`) membuka notch (`open=true`) dan membangunkan mata; hover keluar menutup setelah **250 ms** kecuali sedang mengetik atau `pinned`.
- Tekan lama **600 ms** pada tombol kiri (bukan target `button/input/textarea/.item/video`, batal bila gerak >6 px atau pointer lepas) → toggle pin; `open=true`. Saat pinned, klik di luar notch → unpin. Setelah unpin dan kursor tidak di atas notch → tutup 250 ms.
- Peek yang clickable dan tidak di-hover menutup otomatis setelah 1500 ms.
- Mode mengetik: backend memberi fokus foreground (AttachThreadInput) dan mematikan click-through; saat selesai mengetik dan kursor di luar → tutup 250 ms.
- Roda mouse:
  - horizontal dominan, cooldown 450 ms, `|dx| ≥ 8` → memutar aktivitas utama Island (`turn ±1`);
  - saat tertutup, pita atas 30 px, cooldown 40 ms, `|dy| ≥ 1` → langkah volume; selama 1200 ms tampil peek volume;
  - saat terbuka, cooldown 350 ms, `|dy| ≥ 4`, kecuali target di `.scroll/.lyrics` atau mode mengetik → ganti halaman (`turnPage ±1`).
- Pager/arrow halaman: panah 28×28 di kiri/kanan (ikhtisar 10 px, opacity .52, hover 1 dengan latar putih 7%), pager titik 4 px di bawah (aktif melebar 12 px memakai `--eye-accent`). Panah/pager hilang pada view lyrics, peek, dan mirror.
- Transisi halaman: keluar 190 ms, masuk 260 ms delay 20 ms ease-out; opacity, geser `dir*18 px`, lift `-3/+5 px`, skala `1 - .04`, `pointer-events` mati saat keluar.
- Drag file OS: `enter/over` memaksa halaman `shelf` dan `dropping=true`; event koordinat dipakai untuk efek glow magnet; `drop` menambah path ke Shelf; `leave` mereset. Screenshot baru otomatis masuk Shelf.
- Jendela tetap click-through di luar siluet notch; mekanisme `WS_EX_TRANSPARENT` dinamis dan hook global dipertahankan.

---

## 7. Komponen shell

### 7.1 Clock / Rest / Charging

- Root clock 3 kolom `88px 1fr 88px`, inset 15 px 18 px 14 px.
- Panel waktu: jam 34 px display weight 750, pemisah berkedip, tanggal kecil.
- Panel kalender: header bulan+tahun 14 px, 7 hari (mulai 3 hari sebelum hari ini, 7 kolom), kotak hari 25 px, hari ini disorot radius 3 px; ringkasan agenda di bawah.
- Panel cuaca: ikon, suhu, deskripsi singkat, lokasi.
- Rest: cuaca+suhu kiri, persen baterai kanan, jam/tanggal/agenda tengah saat `clock`, lalu berganti mata saat idle. Label cuaca default "Memuat cuaca"; lokasi membersihkan akhiran ", Rawalumbu" atau fallback "Pengasinan" hanya saat data belum ada.

### 7.2 Island (aktivitas utama + maksimal 2 sampingan)

- Padding `0 12px 0 8px`, gap 8. Aktivitas: `call`, `timer`, `download`, `music`. Urutan prioritas `call > timer > download > music`.
- Penyusunan: musik dengan lirik (`lyric=true`) didahulukan sebagai main; sisanya dirotasi oleh `turn`; `main = list[0]`, `side = list[1..3]`.
- Lebar utama: musik+lirik 380, musik 200, call 230, download 280, timer 200. Lebar samping: call 86, timer 84, download 92, musik 56. Total = jumlah lebar + `islandDots`.
- Musik: cakram sampul 20 px berputar (`spin 6s steps(30)`), lirik baris kecil atau waktu; equalizer 4 bar di kanan; mode lirik padding kanan 26 px.
- Timer: cincin progres 20 px, waktu besar 14 px display 600; warna fase fokus accent, istirahat `info`.
- Panggilan: badge 20 px accent radius 6 ikon telepon, label aplikasi, durasi mono 11.5 accent, tombol mute 20×20 radius 6 (state off memakai `danger`).
- Unduhan: ikon panah accent 14 px, nama file 11.5/600 ellipsis, meta 9.5 muted (`bytes / total · speed` atau "Dijeda"), meter 48 px berisi persen mono 10.5 + bar 2 px; total tidak diketahui → "…" + animasi sweep. Samping: ikon panah + persen.
- Sampingan lain: pemisah vertikal 1×14 gradient putih 22%; musik cakram 16 px + bar; timer cincin 18 px + angka; panggilan ikon + durasi.
- `Bars.svelte`: 4 bar 3×13 px, gap 2, radius 2, putih .9. Tanpa data meter: tinggi bergantian 45/90/60/100% dengan animasi `eq 1.2s steps(6) infinite alternate` dan delay -0.4/-1/-0.6 dtk. Dengan meter: skala langsung dari 4 level audio (pembaruan ±8/dtk, minimum .12).
- Label durasi: `m:ss` atau `h:mm:ss`; format byte `id-ID` (desimal koma, ribuan titik; GB/MB/KB/B; satu angka desimal bila nilai < 10).

### 7.3 Peek

- Semua jenis: `notification`, `screenshot`, `download-done`, `meeting`, `update`, dan status sistem `volume`, `muted/brightness`, `mic`, `caps`, `language`, `power`, `network`, `output`, `earbuds-low`, `update-info`, `camera`, `mic-in-use`, `timer`, `water`, `todo`, `calendar`, `weather-tip`.
- Layout umum: inset 0, padding `0 22px 0 16px`, gap 12. Tile ikon 38×38 radius 8, latar warna + alpha `22`, ikon outline 18 px stroke 2. Judul display 13/600, detail 11.5 muted-strong; bar level 92×4 (baterai versi pendek 56×4) dengan nilai mono 12.5/600.
- Notifikasi: padding `0 24px 0 18px`; avatar/foto 42 px + badge aplikasi 17 px atau app-icon 38 px radius 6; nama aplikasi mono uppercase 9 px muted; judul 13 px display 600; isi 11.5 muted-strong; tombol aksi mono 9 px uppercase. Focus ring accent 2 px.
- Screenshot (`shot`, 360×96): thumbnail 116×68, judul, nama file, tombol "Buka" dan "Lihat di folder".
- Meeting: ikon kalender amber, teks waktu ("Mulai 2 menit lagi"), tombol "Cek kamera" dan "Gabung" (primary).
- Update: ikon unduh biru, ajakan pasang/restart; klik menjalankan aksi update.
- Level/status: ikon tile berwarna sesuai jenis; nilai dan bar level memakai token di atas.
- Antrean/kedaluwarsa: notification saat peek sekarang notification → antre (maks 4 tampil berurutan, urut terlama dulu). TTL: meeting 30 dtk; screenshot/update/download-done 6 dtk; notification 4.5 dtk (3.2 dtk bila ada antrean); todo/calendar/update-info/earbuds-low/weather-tip 5 dtk; default 2.2 dtk. Prioritaskan pesan penting; jangan menumpuk.
- Saat peek notification/meeting/download-done, ukuran `notify` 380×72; screenshot `shot` 360×96; lainnya 310×60.
- Aksi klik: notification → `open_app(aumid, id)`; update → pasang update; download-done → `open_download(path)`; camera → buka Mirror; meeting → jalankan link.
- Pesan timer: fase istirahat selesai "Waktunya istirahat" / "Sesi fokus selesai"; fase fokus "Istirahat selesai" / "Siap fokus lagi?".
- Weather tip muncul saat deskripsi cuaca berubah, dengan urutan klasifikasi dan teks:
  1. badai/petir: ikon alert, `#ff6b7f`, "Badai dan petir" / "Sebisa mungkin tetap di dalam rumah ya";
  2. hujan/gerimis: ikon drop, `#8fd0e8`, "Hari ini akan hujan" / "Hari bakal hujan, sedia payung sebelum keluar ya";
  3. kabut: ikon cloud, `#aaa6ae`, "Kabut cukup tebal" / "Hati-hati di jalan, nyalakan lampu kendaraan";
  4. berawan/mendung: ikon cloud, `#aaa6ae`, "Hari ini mendung" / "Bawa jaket tipis sebelum keluar ya";
  5. suhu ≥33°: ikon sun, `#f0c070`, "Panas yang berlebihan" / "Hari panas banget, minum air yg banyak ya";
  6. suhu ≤21°: ikon wind, `#8fd0e8`, "Hari cukup dingin" / "Pakai jaket biar tidak kedinginan ya";
  7. lainnya: ikon sun, `#8fe6b4`, "Cerah seharian" / "Jangan lupa sunscreen sebelum keluar ya".

### 7.4 Player dan lirik

- Layer `player`/`lyrics` menempati notch 400×132 atau 500×140 saat split. Padding `6px 48px 24px`.
- Cover 44×44 radius 8 (mode split 40×40 radius 6); header jam mono 9 px uppercase di tengah dengan bar equalizer di kanan; judul display 13.5/600; artis 10.5 muted; progres mono 10 px dengan lebar label waktu 34 px dan bat 2 px (area klik 12 px) memakai tint musik; kontrol sebelumnya/putar/berikut 18 px (tombol putar 24 px), gap 22 (split 12); tombol lirik 20×20 di kiri.
- Ikon mode split: panel lirik di kanan dengan border kiri .5 px putih .1 dan fade atas/bawah. Baris lirik display 14/500; baris aktif 600 + tint musik; baris lewat opacity .18; belum lewat opacity .3; baris nonaktif skala .94; daftar digeser `transform .7s cubic-bezier(.22,1,.36,1)` agar baris aktif di tengah. Lirik polos 13 px line-height 1.5, scroll.
- Fade atas/bawah dan glow ambient sampul (radial dari warna dominan sampul, blur 14 px; fallback hijau `#226f36`) dipertahankan.
- Teks keadaan lirik: "Mencari lirik…", "LRCLIB tidak bisa dihubungi", "Lirik belum tersedia untuk lagu ini".
- Mini lirik di clock hanya bila `smallLyrics && media.playing && lyrics.synced`; baris aktif dihitung dengan `currentLine` (+0.25 dtk); baris kosong/`♪` tidak ditampilkan; jadwalkan bangun pada batas baris berikutnya.

### 7.5 Mirror

- Ukuran 400×132. Kamera 176×99 radius 8 di kiri, video dicerminkan horizontal; latar `#050b07`, inset .5 px putih 12%. Pesan error: "Akses kamera ditolak" untuk NotAllowedError, selain itu "Kamera tidak bisa dibuka".
- Sisi kanan: judul display 13/600 + teks "Cek kamera" dengan titik live 6×6 accent dan halo 3 px; detail mono 9.5 muted, isi judul meeting atau "Pastikan wajah terlihat jelas"; tombol "Selesai" (primary) dan "Gabung" (hanya bila link ada). Semua tombol mono 9/600 uppercase.
- Dibuka dari peek meeting atau aksi `camera`: set pin + `set_mirror(true)` + `open=true`; tutup: unpin, `set_mirror(false)` setelah 3000 ms; "Gabung" menutup lalu membuka link https.

---

## 8. Halaman (chrome 400×132)

Chrome halaman: panah kiri/kanan di tengah vertikal, pager titik di bawah, konten di antara. `ShelfPage` adalah satu-satunya halaman dengan tab internal.

### 8.1 Tugas (`TodoPage`)

- Root padding `10px 42px 19px`, kolom. Header tinggi 26, garis bawah 2.5 px putih 40%, judul "Tugas" 15/600 tracking .015em putih; tombol "Tambah +" 22 px tinggi, radius 6, teks 9/600 uppercase tracking .06em, muted; hover text + underline.
- Saat mengedit: form tinggi 28, gap 6, input teks flex 1 placeholder "Tugas baru…" (aria "Nama tugas"), input waktu `type=time` lebar 78 mono 10 tabular, tombol simpan 26×26 radius 5 accent + ikon centang. Enter simpan, Escape batal, blur ke luar form menyimpan bila teks tidak kosong.
- Daftar `ul.scroll` flex 1, overflow-y auto tanpa scrollbar. Tiap baris flex gap 9, tinggi minimum 28, font 12 tanpa pemisah. Tombol centang bulat 16×16 border 1.5 px; **quirk lama**: state selesai tidak menggambar centang, hanya teks opacity .36 + line-through. Label flex 1 ellipsis putih .94; hover text; baris kalender berwarna `#8fd8e8`. Chip waktu mono 9.5 muted + ikon jam 9 px (min-width 42), disembunyikan bila tanpa jam. Tombol hapus 18×18 muncul saat hover/focus.
- Kosong: "Belum ada tugas" + "Tambah satu, bisa dengan jam pengingat." (mono 9).
- Data: `todo.json`, task `{id, text, time, done, doneAt?, remindedOn?}`; id = epoch ms; tambah mengabaikan kosong; edit kosong mempertahankan teks lama; selesai mengisi `doneAt`; saat load, task selesai sebelum tengah malam lokal hari ini dibuang. Pengingat: tiap task belum selesai dengan jam dan belum diingatkan hari ini dijadwalkan pada jam itu; waktu yang sudah lewat berbunyi segera; bunyi chime + peek `{kind:'todo', text, time}`, tandai `remindedOn`, simpan. Saat mengetik panggil `begin_typing`/`end_typing`.

### 8.2 Air (`WaterPage`)

- Root padding `9px 42px 18px`. Header tanpa border: "Air" display 15/600 accent; "Hari ini" mono 9.5 uppercase; switch pengingat di kanan (track 24×14 radius 7, knob 10 px; aktif accent).
- Tombol "Minum {glassMl} ml" tinggi 28, padding 0 12, radius 6, latar accent, teks accent-ink mono 9/700 uppercase, ikon tetes 11 px; hover accent-strong.
- Isi: angka mono 32/600 accent + unit "L" + "dari {goal} L" mono 9.5; bar progres tinggi 2 px; status mono 9.5: "Pengingat nonaktif" (saat off), "Target tercapai" (≥100%), atau "{pct}% hari ini".
- Grafik kanan 74×56: bar per jam aktif (default 08–20), radius 1, putih 16%, jam aktif accent, animasi `water-bar 2.8s` bergantian, label jam pertama/tengah/terakhir mono 8.5.
- Data `water.json`: log `{t, ml}`; minum memangkas log >7 hari, menambah `{t: now, ml: glassMl}`, simpan; total hari ini = jumlah `t ≥ awal hari lokal`; grafik mengelompokkan jam `waterFrom..waterTo`.
- Pengingat: `next = max(open, ...log.t) + remindEvery menit`; bila ≥ tutup → besok `open + interval`; bila target tercapai → jadwalkan saat `close`; minimum 1 menit; saat berbunyi hanya jika dalam jam aktif dan target belum tercapai → chime + peek `{kind:'water', today, goal}` lalu jadwal ulang.
- Switch memanggil `get_settings → ubah waterEnabled → save_settings` dengan rollback error; halaman dihapus dari pager saat false.

### 8.3 Fokus (`TimerPage` / Pomodoro)

- Grid: header 26 px, garis 2.5 px putih 40, fase, konten utama, progres 5 px. Padding `10px 42px 19px`.
- Header: "Mode Fokus" display 15/600 + tombol teks "Set waktu" 10 px muted-strong. Label fase "Fokus" / "Istirahat" 11 px; aktif putih 700.
- Konten: angka timer display 34/750 tracking 2 px tabular accent (fase istirahat `info` `#8fd8c4`), pemisah vertikal 2×30, tombol "Jeda"/"Mulai" dan "Ulang" (tinggi 28, radius 6, latar 30% eye-accent, teks 10/600); bar progres 5 px dengan marker 4×10 px.
- Timer **tidak dipersist**. Fokus default 25 menit, istirahat 5 menit (dari settings); state `phase focus|break`, `running`, `left` detik, `endsAt`. Mulai menjadwalkan; jeda menyimpan sisa (ceil); reset/select mematikan timer dan mengisi ulang durasi; "Set waktu" hanya mengubah menit fokus 1–120 di memori (prompt lama tetap perilaku yang dipertahankan).
- Saat habis: ganti fase, chime, peek timer; fokus selesai auto-start istirahat; istirahat selesai menunggu pengguna.
- Timer dianggap aktif/berjalan di Island jika `running || left < length` (timer yang dijeda di tengah tetap tampil).

### 8.4 Shelf + tab Clipboard (`ShelfPage`)

- Root padding `9px 40px 14px`, kolom, overflow hidden; kelas `dropping` dan `clearing`. Saat drag, glow radial 148×148 mengikuti kursor (`rgba(143,230,180,.34)→transparent`), animasi magnet 1.3 s.
- Header tinggi 35, garis bawah 2.5 px putih 40%, judul "Shelf Board" display 15/600; tombol bersihkan (tempat sampah 24×24) muncul bila ada item; tab di kanan: ikon lemari (Shelf) dan clipboard (Clipboard), masing-masing 19×22, opacity .38 → 1 saat aktif. Tab Clipboard adalah fitur clipboard efektif.
- Tab Shelf:
  - kosong: zona border 2 px `rgba(114,153,119,.58)` radius 8, ikon 22, teks "Tarik file ke sini";
  - saat dragging: zona hot border putus-putus accent-line radius 8, latar accent-soft, ikon `shelf-down` 24 dengan animasi bob;
  - daftar item: flex horizontal, gap 6, overflow-x auto, tanpa scrollbar. Kartu 76 px lebar, radius 8, border line, latar putih 3%, padding 4 5 3, animasi `shelf-attach 260ms` dengan stagger `min(i,8)*36ms`; hover border accent-line/latar 8%; thumbnail 46×38 radius 6; gambar untuk ekstensi png/jpg/jpeg/gif/webp/bmp; folder ikon 20 px; file lain ikon 28×30 + badge ekstensi 6 px; nama 10.5 px 2 baris ellipsis; ukuran mono 9 ("Folder" untuk direktori, format byte `id-ID`).
  - Kartu punya tombol salin (kiri atas 16×16) dan hapus (kanan atas 16×16), muncul saat hover; klik salin adalah no-op lama karena path sudah ada di Shelf (filter duplikat) — jangan ditafsirkan sebagai fitur baru. Hapus memanggil `shelf.remove(path, true)` sehingga file di `AppData\Ghyna\Shelf` ikut dibuang; file asli di luar Shelf tidak dihapus.
  - Klik kartu (tanpa drag) membuka path via shell. Drag pointer ≥6 px memulai drag keluar dengan ikon badge 64×64 radius 8 (teks ekstensi/`DIR`/`FILE`); drop sukses memanggil `shelf.remove(path, false)` tanpa menghapus file. Batal drag tidak menghapus item.
  - Tombol bersihkan: animasi terbang 420 ms lalu simpan daftar kosong + `shelf_discard` semua file Shelf.
- Tab Clipboard:
  - kosong: border 2 px hijau, ikon clipboard 22, teks "Belum ada salinan";
  - daftar item: baris tinggi minimum 27, radius 6, border line, padding 4 7, gap 8; jenis gambar `▧` / teks `≡` (17 px); ringkasan 10 px: gambar "Gambar · {w} × {h}", teks preview; aksi kanan 9 px "Salin" atau "Tersalin" (accent, 1200 ms).
  - Klik baris → `clipboard_copy(id)`; tombol bersihkan menunggu 420 ms lalu `clipboard_clear()`. Error tidak ditampilkan. Tidak ada hover tambahan pada baris clipboard.
- Data `shelf.json`: item `{path, name, size, dir}`; `dir = size === 0 && !name.includes('.')`; `shelf_add` memvalidasi path dan mengembalikan ukuran; saat load, `shelf_add(saved)` lalu buang yang null lalu `shelf_gc(keep)`; tambah memfilter duplikat, prepend, maksimum **24** item, simpan; hapus memanggil `shelf_discard` hanya untuk file di dalam folder Shelf; GC menghapus file Shelf tak terdaftar yang lebih tua dari 600 dtk.
- Tidak ada tombol pemilih file; file masuk lewat drag OS, screenshot, atau event clipboard.

### 8.5 Notifikasi (`NotifPage` / tab Notif)

- Root padding `9px 40px 14px`. Header 22 px: "Notifikasi" display 13/600 accent; chip jumlah `{n} aktif`/`kosong` mono 8.5 muted; hint kanan `hilang dalam {round(ttl/1000)} dtk` mono 8 muted.
- Kosong: ikon lonceng 18 + "Belum ada notifikasi" + "Notifikasi aplikasi tersimpan {secs} detik. Notifikasi sistem dilewati." (mono 9.5 dan UI 9).
- Daftar: baris tinggi minimum ~30, radius 6, border line, padding 3 6 4 4, gap 8; animasi masuk `notif-in 240ms`; hover border putih 20%/latar 7%; ikon muka 24×24 radius 7 (foto `photo ?? icon`, fallback lonceng 14); judul 11/600 ellipsis + nama aplikasi mono 8 uppercase muted; isi 9.5 line-height 1.25 muted-strong (bila ada). Bar masa hidup 1.5 px di bawah, latar putih 5%, isi accent opacity .55, `scaleX(left)` dengan `left = max(0, 1 - (now - at)/60000)`. Klik baris → `open_app(aumid, id)`. Tidak ada tombol dismiss/clear/swipe.
- Host: history maksimum **8** item, TTL **60 detik**, disimpan di memori (`notifHistory`); saat tab muncul setelah `now`. Listener notifikasi membuang SYSTEM_TOAST (aumid berawalan `windows.` / `notifyicongeneratedaumid_` atau mengandung `immersivecontrolpanel`) dan mengabaikan notifikasi selama Pomodoro fokus berjalan. Toast live tetap tampil sebagai peek notifikasi terpisah.

### 8.6 Pengaturan (`settings`)

- Jendela terpisah "Pengaturan Ghyna", ukuran **460×640**, tidak resizable, singleton; route `/settings`; mode `?preview` adalah demo tanpa backend dan bukan target runtime.
- Memuat `get_settings`, lalu `notification_apps` (gabungan AUMID dari registry notifikasi HKCU, listener aktif, dan settings; nama dari DisplayName registry/name, urut case-insensitive).
- Menyimpan seluruh objek via `save_settings` (optimistik) dan menampilkan banner "Tersimpan" 1500 ms; backend menulis `settings.json` rapi dan mengirim event `settings` agar notch menerapkan langsung. Angka disimpan saat berubah, dibulatkan/di-clamp ≥0 di UI; switch langsung tersimpan.
- Field Settings: `weatherCity`, `focusMinutes` (25), `breakMinutes` (5), `glassMl` (250), `goalMl` (2000), `waterFrom` (8), `waterTo` (21), `remindEvery` (60), `waterEnabled` (true), `mirrorNotifications` (true), `notificationFilter` (false), `notificationApps` ([]), `calendarUrl` (""), `smallLyrics` (true), plus `shortcuts` (5 default: Kunci/lock, Sleep/sleep, Screenshot/screenshot, Downloads/downloads, Kamera/camera).
- Kartu berurutan:
  1. **Notifikasi**: "Tampilkan di notch"; "Hanya aplikasi terpilih"; pemilih aplikasi + counter + tombol "Semua"/"Kosongkan"/"Muat ulang"; peringatan bila 0 aplikasi; tip mematikan Do Not Disturb serta tombol membuka pengaturan DND (`open_dnd_settings` → `explorer ms-settings:notifications`). Saat filter ON dan daftar kosong sementara ada aplikasi, pilih semua AUMID.
  2. **Musik**: "Lirik di notch kecil" (`smallLyrics`).
  3. **Kalender**: input URL ICS tipe password; disimpan trim; catatan bahwa URL tersimpan plaintext di `settings.json`; kosong = nonaktif.
  4. **Pomodoro**: menit Fokus dan Istirahat.
  5. **Minum air**: toggle + target/ukuran gelas/jam aktif/interval.
  6. **Lokasi cuaca**: tampilkan nama kota atau "lokasi Windows (kalau diizinkan)"; tombol "Pakai lokasi Windows" → `weatherCity=null`; pencarian kota via Open-Meteo geocoding → simpan `{name, latitude, longitude}` (detail tidak disimpan).
  7. Footer "Perubahan tersimpan otomatis."
- Ikon/tombol dan teks persis mengikuti source lama.

### 8.7 Komponen mati / tidak dipasang

Source lama masih memuat beberapa berkas yang tidak dirender: `ClipboardPage.svelte` (digantikan tab Clipboard di ShelfPage), `ShortcutsPage.svelte` (tidak ada di daftar halaman; default shortcuts tetap disimpan), dan route `preview` (mock statis Frost). Port 1:1 **tidak memasang** halaman-halaman mati itu; clipboard dilakukan lewat tab Shelf. Jika suatu saat dihidupkan, itu keputusan produk baru dan wajib dicatat di sini.

Quirk yang sengaja dipertahankan sampai diputuskan lain: centang tugas selesai tidak tampak, tombol salin di kartu Shelf no-op, pengaturan waktu fokus via prompt tidak persisten, background putih kartu/ikon menggunakan aturan CSS lama. Jangan memperbaiki tanpa mencatat keputusan.

---

## 9. Layanan dan perilaku yang wajib diport

### 9.1 Media, cover, lirik

- Musik dari **Windows GSMTC** (sesi media apa pun): judul, artis, album, sampul, aplikasi sumber, status main, posisi, durasi, `updatedAt`. Event `media` (atau null). Posisi berjalan diekstrapolasi dari `updatedAt` (atau `receivedAt` bila >6 jam) dan di-clamp ke durasi. Kontrol main/jeda, berikut/sebelumnya, seek.
- Cover: pakai sampul media; bila kosong atau sumber browser, cari via iTunes Search (batas 8 hasil, skor judul/artis/album, ambil artwork `600x600bb`, maks 5 MB, sniff JPEG/PNG/WEBP → data URL). Cache per judul/artis/album. Warna dominan sampul untuk tint/glow dihitung dari gambar 32×32 (saturasi, luminans, bobot; lift; fallback null).
- Lirik: LRCLIB API (`https://lrclib.net/api`): `cleanTrack` membuang noise judul resmi/video/lyrics/remaster/live/feat dsb dan menukar judul/artis untuk sumber browser; cache hanya hasil ditemukan (`lyrics:v1:artist|title|durasi`); coba `/get` dengan track/artist/album/duration, lalu `/search` synced dengan durasi selisih <6 dtk, lalu search pada fallback, lalu plain; request hanya melalui `lyrics_fetch` dengan prefix `https://lrclib.net/api/`. Parse LRC multi-timestamp `[m:ss(.xx)]`, baris kosong → `♪`, urut waktu; `currentLine` memakai toleransi +0.25 dtk. Mode `smallLyrics` juga menentukan apakah lirik di-fetch saat player tidak dibuka; `lyricsOn` reset saat media null.

### 9.2 Kalender

- URL dari settings; `fetch_calendar` mengubah `webcal://` → `https://`, wajib https, kosong → string kosong. Fetch ulang tiap 15 menit; parser ICS: VEVENT, properti `DTSTART/DTEND/SUMMARY/LOCATION/DESCRIPTION/URL/RRULE/EXDATE/RECURRENCE-ID/STATUS`; tanggal UTC/IANA TZID/lokal; recurrence DAILY/WEEKLY (BYDAY, INTERVAL, COUNT, UNTIL), lainnya sekali; batas 2000; jendela sampai akhir besok lokal (+2 hari). `meeting_link` mencari URL meeting (Teams/Meet/Zoom/Webex) di LOCATION/URL/X-GOOGLE-CONFERENCE/DESCRIPTION.
- Pengingat acara non-all-day: offset `[10, 2, 0]` menit sebelum mulai bila ada link, `[10, 0]` bila tanpa link; hanya dijadwalkan jika waktu pengingat > sekarang dan < 2 hari; before 2 → peek meeting dengan link, selain itu peek calendar. `nextEvent` adalah acara non-all-day pertama yang belum berakhir. Teks tanggal/jam `id-ID`.

### 9.3 Cuaca

- BMKG: `https://cuaca.bmkg.go.id/api/presentwx/coord?lon=&lat=`, wajib `data.lokasi` dan `data.cuaca`; bila ada `adm4`, ambil prakiraan 5 entri waktu ≥ sekarang dari `https://api.bmkg.go.id/publik/prakiraan-cuaca?adm4=...`; hasil `{temp, icon, description, location, humidity, wind, forecast}`; pilih ikon sesuai prioritas badai/petir, hujan lebat, hujan/gerimis, kabut/asap, cerah berawan, berawan, cerah, default (malam 18.00–06.00), fallback `☀` dan deskripsi "Memuat cuaca"/"Kondisi tidak diketahui".
- Lokasi: `weatherCity` bila diisi; bila null pakai geolokasi Windows (WinRT Geolocator, max age 30 menit, timeout 10 dtk), fallback Jakarta hanya bila gagal. Refresh 30 menit.
- Pencarian kota Open-Meteo: `https://geocoding-api.open-meteo.com/v1/search?name=&count=6&language=id`.

### 9.4 Sistem, daya, audio

- Daya/baterai via `GetSystemPowerStatus` + listener power setting: percent, charging; event `power` dan peek power saat status charging berubah; warna mata/latar mengikuti aturan baterai.
- Volume dan mute via endpoint audio default; brightness via WMI/power setting; Caps Lock dan bahasa keyboard via low-level keyboard hook + layout thread foreground (LCID → locale name); jaringan via WinRT NetworkInformation; kamera/mikrofon in-use via registry ConsentStore (termasuk NonPackaged), fallback camera power, dan hanya memicu peek untuk aplikasi baru; `set_mirror` mengecualikan proses sendiri.
- Audio output: daftar output, ganti default via `IPolicyConfig::SetDefaultEndpoint` (perilaku lama dipertahankan), battery earbuds via DeviceInformation (peringatan <15%), meter 4 bar via `IAudioMeterInformation` (peak → sqrt + falloff, dikirim ±8/dtk ke UI saat Island musik tampil). Mic mute toggle dan event `mic-muted`. Chime pengingat: dua nada sinus 880 Hz dan 1318.5 Hz berjarak 180 ms, gain 0 → .18 dalam 20 ms lalu eksponensial ke .001 selama .9 dtk; implementasi native tanpa AudioContext.
- Screenshot: pantau folder Screenshots Windows untuk file baru (png/jpg/jpeg) → peek screenshot dan tambah ke Shelf; klik membuka folder/berkas.

### 9.5 Notifikasi Windows

- Listener `UserNotificationListener` (izin diminta) + polling registry notifikasi + pembacaan database `wpndatabase.db` untuk payload dan aktivasi toast; dedupe ID; maks 4 berurutan; hormati `mirrorNotifications`, `notificationFilter`, `notificationApps`; jangan dobel saat DND; lewati SYSTEM_TOAST.
- Klik membuka aplikasi/percakapan sumber via toast activation (`INotificationActivationCallback` atau ToastActivatorCLSID dari manifest/registry/WindowsApps; fallback buka AppsFolder), lalu hapus notifikasi dari Action Center. Buka pengaturan DND lewat `ms-settings:notifications`.
- Payload gambar: app logo/photo dari toast XML/database; batas ukuran 4–6 MB, sniff MIME.

### 9.6 Clipboard

- Message-only window + `AddClipboardFormatListener`; baca teks Unicode (≤20.000 karakter) atau DIB (≤32 MB); tolak item yang ditandai ExcludeClipboardContentFromMonitorProcessing / Clipboard Viewer Ignore / CanIncludeInClipboardHistory=0.
- Dedupe, simpan di memori maksimum 20 item (teks atau gambar), thumbnail gambar 72 px; jangan memantulkan kembali penulisan sendiri. `clipboard_copy(id)` memindahkan item ke teratas dan menulis ulang ke clipboard; `clipboard_clear`. `ClipEntry {id, kind: text|image, preview, width?, height?}`; event `clipboard`.

### 9.7 Unduhan, panggilan, shortcut, tray, tuck, hover

- Unduhan: watcher partial browser (`.crdownload/.part/.partial` di folder Downloads + folder kustom Chromium) dan riwayat SQLite Chrome/Edge/Brave; status tumbuh, baru, dijeda (file terkunci), selesai (≤60 dtk) → event `download` + peek `download_done`, tombol buka folder. Bridge HTTP lokal `127.0.0.1:47823` untuk ekstensi browser (POST `{downloads:[...]}`, TTL 15–60 dtk, CORS) dipertahankan.
- Panggilan: deteksi sesi mikrofon dari ConsentStore; klasifikasi Teams/WhatsApp/Zoom/browser (browser baru dihitung setelah aktif >10 dtk; aplikasi nyata mengalahkan browser) → event `call {app, start}`, durasi di Island, tombol mute; null saat selesai.
- Shortcuts: aksi lock (`LockWorkStation`), sleep (thread 400 ms lalu `SetSuspendState`), screenshot (`ms-screenclip:`), downloads (buka folder), open (target/quotes via ShellExecute), `camera` hanya lewat onCamera di komponen lama, lainnya error "Pintasan belum diatur"; index hilang error "Pintasan tidak ada". UI Shortcuts tidak dipasang.
- Tray: menu "Mulai bersama Windows" (check autostart), "Pengaturan…", "Muat ulang notch", "Cek update (vX)", separator, "Keluar" (tulis penanda `exited-by-user` di data native). Autostart plugin lama diport ke registry Run native. Single-instance dipertahankan. Watchdog/heartbeat native internal; jangan pakai Scheduled Task/watchdog lama.
- Tuck/fullscreen: watcher foreground + UIA. Jika ada kontrol UIA clickable di bawah 5 titik notch atau window foreground menutupi notch dan ada kontrol UIA di bawahnya → tuck ke 6 px; bila window biasa menutupi notch, re-topmost. Jangan tuck bila fullscreen milik sendiri; pulihkan saat foreground berubah. Hover/eyes global hook (`WH_MOUSE_LL`), click-through `WS_EX_TRANSPARENT` hanya saat di luar notch dan tidak mengetik/pin.
- Tray/log: tulis `ghyna.log` di folder data native, rotasi >512 KiB; `exited-by-user` mencegah watchdog menghidupkan ulang.
- Log status pemetaan modul ada di `docs/port-plan.md`.

---

## 10. Kriteria paritas dan status

Port dianggap setara bila, pada DPI 100/125/150/200%:

- Semua ukuran/state pada §4 muncul dengan bentuk, radius, cove, warna, bayangan, tipografi, teks, dan durasi gerak yang sama dengan source lama.
- Urutan halaman dan kondisi kemunculan Notif/Air benar; interaksi hover/leave, pin 600 ms, klik luar, typing, wheel volume/halaman/aktivitas, drag Shelf, dan Mirror berfungsi.
- Idle clock → awake 6 dtk → sleep 30 dtk, kedip, lirik pandang kursor, wink, wave, warna baterai/charging berfungsi.
- Semua layanan §9 berjalan tanpa Tauri/WebView; tidak ada data lama yang terbaca/diubah tanpa persetujuan; tidak ada `latest.json` lama yang terbit.
- Screenshot pembanding lama vs native dicatat; defect dan quirk yang disengaja terdokumentasi.

**Status implementasi saat kontrak ini ditulis:**

- Selesai di repo native: kerangka upgrade, modul murni `island`, `media`, `lyrics`, `calendar`, `settings`, `store`, `paths` beserta unit test (validasi compile lewat CI).
- Belum: renderer native masih prototipe Bara dari commit `55e1ab7`; seluruh shell/layer tampilan lama, toolkit UI, service Windows (GSMTC, lirik jaringan, audio, notifikasi, clipboard, unduhan, panggilan, Shelf OLE/share, shortcuts, tray, autostart, tuck watcher), halaman, Settings, dan penggantian geometri Bara belum diimplementasi. Jangan menyebut aplikasi sudah menjadi port Ghyna lama sebelum lolos kriteria di atas.

## 11. Keputusan terbuka

- Folder data: sementara tetap `%LOCALAPPDATA%\GhynaRust`; membaca data lama hanya bila pengguna meminta eksplisit.
- Mekanisme update baru (tanpa aset/latest.json lama).
- Apakah halaman mati (Shortcuts, ClipboardPage terpisah) atau quirk UI lama akan diperbaiki di luar port 1:1.
- Fallback font bila SF Pro/SF Mono tidak terpasang di Windows (pakai stack lama: Segoe UI/Cascadia Mono).
- Bentuk final tray/autostart/updater native.
