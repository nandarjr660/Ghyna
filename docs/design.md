# Ghyna — Kontrak Desain "Bara"

> **Status: DRAFT — arah produk dikoreksi 1 Desember 2026.**
> Ini adalah spesifikasi aplikasi Windows baru dalam proyek Rust terpisah, bukan instruksi untuk mengganti source Ghyna yang berjalan. Nusa menjadi referensi konsep halaman dan interaksi, bukan salinan visual. Dari Ghyna lama hanya konsep mata idle yang interaktif serta mesin lirik (sumber, pencocokan, timing kata, dan efek) yang diwariskan lalu disesuaikan. Siluet pil berlekuk dan hitam utama adalah keputusan visual pengguna.
> Pengguna memilih menghentikan tahap FigCraft dan langsung merencanakan build. Frame FigCraft yang sudah ada adalah referensi sebagian keadaan, bukan persetujuan untuk seluruh perilaku aplikasi baru.

---

## 0. Ringkasan satu layar

Ghyna tetap **pil hitam** yang menempel di bibir layar, tetapi berhenti menjadi kaca mengkilap. Ia menjadi **instrumen kecil matte yang hangat dan hidup**:

- **Bentuk:** **pil dengan lengkungan cekung di kiri/kanan atas, seperti Ghyna sekarang.** Badan lebih tebal dan memiliki bibir 6 px di dalam; siluet luar tidak diubah menjadi ubin.
- **Material:** hitam pekat matte, tinta parchment, garis kuningan, aksen terakota. Tanpa blur, tanpa glassmorphism, tanpa glow.
- **Perilaku:** aplikasi baru tidak mengikuti alur Ghyna lama secara umum. Mata idle tetap interaktif; urutan jam/cuaca, durasi tidur, dan pemicu membuka panel di bawah adalah usulan yang perlu divalidasi pada prototype, bukan paritas wajib.
- **Karakter:** dua mata parchment yang tenang. Saat musik aktif, mata minggir dan memberi tempat pada musik.
- **Tipografi:** **Fraunces** untuk waktu, judul, dan lirik; **Hanken Grotesk** untuk UI. Ukuran teks minimum 11 px.
- **Navigasi:** delapan halaman dengan urutan yang ditetapkan pengguna: **Kini · Musik · Tugas · Fokus · Air · Rak · Clipboard · Notif**. Clipboard ditambahkan tepat setelah Rak. Nusa tetap referensi konsep interaksi, bukan penentu urutan halaman.
- **Progres:** garis tipis di dalam bibir notch; mini lirik tetap memakai cincin progres sampul dan visualizer, sedangkan peek baterai memakai cincin persentase fungsional di **sisi kanan**. Tanpa shimmer.
- **Prinsip:** satu hal penting dalam satu waktu; idle benar-benar diam; setiap keadaan jujur; teks dan target klik cukup besar.
- **Target audit:** tidak ada temuan P1, skor review ≥ 32/40 (baseline 23/40).

---

## 1. Dasar produk dan audit

### 1.1 Produk

Produk baru adalah notch Windows untuk laptop pribadi dan beberapa teman. Cakupannya delapan halaman (§8.1), musik/lirik, serta keadaan sistem yang relevan. Produk harus ringan, tidak menghalangi klik, dan tidak merebut fokus.

[`ghyna.md`](ghyna.md) hanya sumber pembanding untuk dua sistem yang diwariskan, bukan spesifikasi fitur atau alur produk baru. Referensi Nusa dipakai untuk memahami model halaman/peek dan pemisahan keadaan, bukan untuk menyalin piksel, kode, atau mengklaim perilaku yang belum teramati. Arsitektur aplikasi baru di §17.

### 1.2 Baseline audit

Audit UI/UX sebelumnya memberi **23/40 (6/10)**. Temuan yang wajib dijawab desain baru:

| Temuan | Akar masalah | Jawaban desain |
|---|---|---|
| Navigasi pager tidak jelas | Titik kecil tanpa label; panah samar | Rel tab berlabel, target 52 × 32 px, underline aktif; panah samping muncul saat kursor di area panah |
| Status simpan palsu | "Tersimpan" muncul sebelum tulis selesai | Status hanya setelah hasil tulis: `Menyimpan…` → `Tersimpan` / `Gagal menyimpan` |
| Lokasi cuaca menyesatkan | Fallback Jakarta diam-diam | Lokasi selalu eksplisit; tanpa lokasi tampil keadaan kosong + "Atur" |
| Notifikasi terlalu cepat hilang | Durasi tetap, tidak bisa ditahan | Minimum 6 detik, berhenti saat hover/fokus, antrean, opsi tanpa auto-tutup |
| Hapus tugas tanpa Undo | Aksi destruktif langsung | Bar Undo 8 detik menggantikan rel tab; tanpa modal |
| Teks dan target terlalu kecil | 10 px, kontras rendah | Lantai 11 px, kontras ≥ 4,5:1, target ≥ 28 px |
| Panel padat | 400 × 132 untuk semua halaman | 480 × 208, hierarki editorial, satu aksi utama per halaman |
| Metadata musik basi | Placeholder diperlakukan seperti data | `Menunggu info lagu…`; tidak pernah memalsukan judul |
| Lirik sempit | Panel terbelah | Halaman lirik penuh 560 × 220, 5 baris, aktif ditandai aturan vertikal |

### 1.3 Yang dibawa dari Ghyna lama

- Karakter **mata idle interaktif**; implementasi, pemicu, dan waktu transisinya boleh disesuaikan dengan aplikasi baru.
- Mesin **lirik**: sumber dan urutan penyedia, pencocokan lagu, cache, waktu baris/kata, sorotan word-by-word, efek, dan fallback. Uji kesetaraan semantik setelah port ke Rust.
- Keputusan visual pengguna: pil hitam dengan lengkungan cekung di atas.
- Prinsip performa: diam berarti benar-benar diam; ini syarat kualitas, bukan kewajiban menyalin alur Ghyna.
- Ghybot dan speech-to-text tetap dibatalkan; jangan dimunculkan kembali.

Halaman atau fitur lain boleh memakai konsep Nusa sebagai referensi dan dirancang ulang. Jangan melakukan migrasi data Ghyna otomatis atau menganggap fitur lama di luar dua sistem tadi wajib dipertahankan.

### 1.4 Yang harus berubah total

| Sekarang | Desain baru |
|---|---|
| Kaca hitam mengkilap, border putih tipis, glow hijau | Hitam matte opaque, garis kuningan, aksen terakota |
| SF Pro / Segoe UI | Fraunces + Hanken Grotesk |
| 150 × 30 → 400 × 132 | 168 × 38 → 480 × 208 |
| Titik pager buta + panah samar | Rel tab berlabel + panah samping muncul saat hover |
| Cincin/equalizer dekoratif di luar konteks | Garis bibir; cincin progres sampul/visualizer mini lirik dan cincin persentase baterai pada peek adalah pengecualian fungsional |
| Lirik terbelah | Lirik satu kolom penuh |
| Lebar dinamis mengikuti isi | Lebar tetap per keadaan, ellipsis |
| Teks 10 px | Minimum 11 px |

---

## 2. Arah visual: "Bara"

### 2.0 Penjelasan sederhana (tanpa istilah desain)

Kalau sekarang Ghyna terlihat seperti **kaca hitam dengan lampu hijau**, desain baru tetap **pil hitam yang sama**, tetapi terasa seperti **enamel hitam matte dengan garis kuningan**:

- Badannya **hitam pekat matte**, bukan kaca. Tidak mengkilap, tidak tembus pandang.
- Teksnya **krem hangat**, seperti tinta di kertas tua. Judul dan jam memakai huruf serif yang lebih lembut; label kecil memakai huruf bersih.
- Aksennya **jingga bata**, bukan hijau neon. Garis tipisnya **kuningan**, bukan border putih.
- Bentuknya **pil yang sama seperti sekarang**, dengan lengkungan cekung di kiri/kanan atas. Tidak diubah menjadi ubin rata.
- Navigasinya **tab bertulis** (Kini, Musik, Tugas, dan seterusnya), bukan titik-titik kecil. Panah samping hanya muncul saat kursor didekatkan.

Yang dibawa dari Ghyna lama hanyalah **mata idle interaktif dan mesin lirik**. Bentuk pil dan warna hitam utama juga dipertahankan atas permintaan pengguna. Cara membuka, navigasi, prioritas keadaan, dan alur keenam halaman lain boleh baru, dengan konsep Nusa sebagai referensi perilaku. Cincin progres sampul dan persentase baterai tetap usulan visual fungsional, bukan klaim paritas seluruh UI.

### 2.1 Satu kalimat

**Ghyna adalah instrumen kecil dari enamel hitam dan kuningan yang diletakkan di bibir layar; ia tenang, hangat, dan hidup, tetapi tidak pernah berubah menjadi mainan.**

"Bara" bukan efek cahaya. Bara adalah **suhu warna**: hitam hangat, kuningan, jingga bata, dan kertas tua. Tidak ada glow, tidak ada gradien dekoratif, tidak ada kaca.

### 2.2 Dunia visual

Bayangkan benda-benda meja kerja pertengahan abad: **papan nama enamel hitam, termometer kuningan, meter VU, almanak cetak**. Semuanya punya permukaan matte, garis presisi, angka yang mudah dibaca, dan sedikit kehangatan dari pemakaian. Ghyna mengambil **logika benda-benda itu**, bukan bentuk literalnya.

- **Permukaan:** flat matte, tanpa tekstur di atas teks. Boleh ada grain 1,5% hanya di badan, tidak pernah di area baca.
- **Garis:** hairline kuningan 1 px sebagai sambungan fisik, bukan dekorasi.
- **Angka:** tabular, tenang, tidak bergaya digital.
- **Karakter:** dua mata abstrak, tanpa mulut, tanpa alis, tanpa anggota badan. Emosi hadir lewat aperture dan arah pandang, bukan ekspresi kartun.

### 2.3 Tanda tangan bentuk

1. **Pil dengan telinga cekung seperti Ghyna sekarang.** Bentuk luar dipertahankan; tidak diubah menjadi ubin rata.
2. **Bibir dalam 6 px.** Zona gelap di bagian bawah badan, dipisahkan garis kuningan. Di sinilah progres, isi baterai, dan garis waktu hidup. Bibir ini berada di dalam siluet pil.
3. **Sudut bawah membulat; telinga cekung di kiri/kanan atas.** Sudut bawah 18–34 px; lengkung telinga 12–24 px.
4. **Mata sebagai isi utama saat idle tenang.** Cuaca, jam, dan baterai tetap muncul sebentar seperti perilaku sekarang, lalu diganti mata.
5. **Rel tab berlabel.** Navigasi adalah bagian dari benda, bukan titik-titik di luar benda.
6. **Fraunces + Hanken Grotesk.** Serif editorial untuk hal yang emosional; sans humanis untuk hal yang operasional.

### 2.4 Referensi perilaku, bukan pixel

Referensi utama tetap Nusa v1.3.0 yang sudah diaudit di [`design-reference/nusa-v1.3.0/`](design-reference/nusa-v1.3.0/). Yang diambil hanya pelajarannya:

- Notch punya beberapa tingkat perhatian, dari mini sampai panel.
- Event singkat menggantikan isi mini, bukan membuka panel.
- Setiap fungsi punya keadaan kosong, aktif, dan selesai.
- Umpan balik drag harus menjelaskan aksi berikutnya ("Lepas untuk menyimpan").

Yang **tidak** diambil: warna biru-ungu, tampilan persis cincin baterai Nusa, titik pager, slider volume, dan tata letak panelnya. Peek baterai Ghyna tetap memakai cincin progres fungsional dengan bentuk, warna moss, dan ikon tersendiri. Siluet pil tetap milik Ghyna; yang dipelajari dari Nusa adalah perilakunya, bukan material atau bentuknya. Gambar charger/volume/Shelf yang dikirim lewat percakapan adalah referensi perilaku; gambar itu tidak disalin sebagai file dan tidak diklaim sebagai aset lokal.

### 2.5 Anti-referensi

- Material Dynamic Island Apple atau notch Mac: kaca, glow, aksen mint, dan cincin. Siluet pil dengan telinga tetap milik Ghyna; yang tidak ditiru adalah material dan perilakunya.
- Glassmorphism, `backdrop-filter`, panel transparan, glow, halo, neon.
- Orbit, HUD sci-fi, gradient mesh ungu-biru, "AI sparkle".
- Kartu-kartu melayang, bento grid, tiga kolom fitur, hero center.
- Maskot dengan mulut, pipi merona, anggota badan, emoji.
- Bounce, pegas berlebih, confetti, shimmer, marquee.
- Nuansa "artisan" palsu: badge vintage, letterpress, tekstur berlebihan, slogan "crafted".

---

## 3. Prinsip desain

1. **Hidup, bukan beranimasi.** Gerakan hanya saat ada perubahan. Saat diam, tidak ada loop dekoratif.
2. **Hangat, bukan lembut.** Permukaan matte dan garis presisi; kehangatan datang dari warna dan tipografi, bukan dari sudut yang berlebihan.
3. **Satu benda, banyak postur.** Semua keadaan adalah anggota keluarga bentuk yang sama; tidak ada kartu atau dialog yang muncul entah dari mana.
4. **Satu hal penting dalam satu waktu.** Event mendesak boleh menggantikan; setelah selesai, kembalikan konteks sebelumnya.
5. **Jujur secara default.** Tidak ada data palsu, progres palsu, atau status simpan palsu. Keadaan kosong menyebut langkah berikutnya.
6. **Terbaca dalam sekali lihat.** Teks minimum 11 px, kontras ≥ 4,5:1, target ≥ 28 px. Label mengalahkan ikon.
7. **Karakter mengalah.** Mata adalah identitas, bukan hiasan. Saat konten datang, mata minggir dengan sopan.
8. **Satu aksen per keadaan.** Terakota menandai hal yang bisa dilakukan atau sedang berlangsung; warna status hanya untuk status.

---

## 4. Sistem bentuk dan ukuran

### 4.1 Geometri

- Notch menempel ke tepi atas monitor. **Sudut atas lurus, dengan telinga cekung `e` di kiri/kanan**, seperti Ghyna sekarang.
- Sudut bawah membulat `r`; badan memakai `border-radius: 0 0 r r` ditambah lengkung telinga. Parameter `e` **bukan 0**.
- **Bibir/plinth** setinggi 6 px di bagian bawah, warna `--shell-deep`, dengan garis kuningan 1 px di atasnya, inset 8 px dari kiri/kanan. Bibir berada di dalam siluet pil.
- Tidak ada border putih terang. Ada garis dalam 1 px `rgba(245,233,215,.06)` dan shadow bawah yang ber-offset.
- Bayangan: `0 10px 24px rgba(18,10,6,.42), 0 2px 6px rgba(18,10,6,.28)`. Tidak ada colored glow.

### 4.2 Ukuran per keadaan (px logis)

| Keadaan | Lebar × tinggi | Radius bawah | `e` | Plinth | Tinggi isi |
|---|---:|---:|---:|---:|---:|
| Tucked (menyingkir) | 168 × 6 | 3 | 0 | 0 | 6 |
| Idle / diam | 168 × 38 | 18 | 12 | 6 | 32 |
| Mini musik | 300 × 48 | 24 | 14 | 6 | 42 |
| Mini lirik | 380 × 48 | 24 | 14 | 6 | 42 |
| Mini fokus | 260 × 48 | 24 | 14 | 6 | 42 |
| Mini panggilan | 280 × 48 | 24 | 14 | 6 | 42 |
| Peek sistem | 340 × 72 | 24 | 16 | 6 | 66 |
| Peek notifikasi | 400 × 88 | 28 | 17 | 6 | 82 |
| Peek screenshot | 360 × 96 | 28 | 17 | 6 | 90 |
| Panel terbuka | 480 × 208 | 32 | 22 | 6 | 202 |
| Panel lirik | 560 × 220 | 34 | 24 | 6 | 214 |

- `e` adalah lengkung telinga cekung; nilainya **tidak 0** dan mengikuti tabel. Bentuk luar tetap pil seperti sekarang.
- **Lebar tetap per keadaan.** Tidak ada resize mengikuti panjang judul/lirik. Teks panjang dipotong dengan ellipsis; versi lengkap ada di panel.
- Skala mengikuti Windows (100–200%). Ukuran di atas adalah px logis, bukan fisik.
- Pada 125% (laptop 1920 px), panel terbuka menjadi 600 × 260 px fisik; masih nyaman dan tidak menutupi layar.
- Jendela native dibuat sekecil keadaan awal yang dibutuhkan, lalu diubah sesuai keadaan. Jangan mempertahankan surface maksimum secara permanen jika itu memunculkan kotak samar atau menghalangi klik.

### 4.3 Plinth (bibir)

Plinth adalah identitas sekaligus alat:

- Latar `--shell-deep`.
- Garis kuningan 1 px di atasnya, inset 8 px.
- **Progres musik:** garis 2 px terakota, inset 8 px, mengisi dari kiri.
- **Baterai saat mengisi (idle):** garis 2 px moss boleh mengisi dari kiri; ikon baterai kecil di kanan tetap muncul seperti perilaku sekarang.
- **Peek charging/unplugged:** ikon dan label/status berada di kiri–tengah; **cincin progres persentase ditempatkan di ujung kanan**, dengan angka persentase terbaca di tengah cincin. Busur menunjukkan persentase baterai aktual; jangan menumpuk semua informasi di kiri. Garis di bibir, bila ditampilkan, menunjukkan sisa durasi peek, bukan persentase baterai kedua.
- **Timer:** garis 2 px terakota, mengisi dari kiri; saat dijeda, garis menjadi 50% opacity.
- **Idle:** hanya garis kuningan; tidak ada progress bar kosong.
- **Peek notifikasi:** garis 2 px honey yang menyusut sebagai sisa waktu, berhenti saat hover.
- Tidak ada ujung membulat besar; radius 1 px. Ini garis alat ukur di dalam pil, bukan elemen pil terpisah.

### 4.4 Elevasi dan tepi

- Shell selalu opaque. Tidak ada transparansi di dalam notch.
- Shadow hanya di bawah; tidak ada glow di sekitar.
- Di wallpaper terang, shell tetap terbaca karena shadow 1 px gelap dan garis dalam.
- Di wallpaper gelap, shell terbaca karena plinth dan garis kuningan.
- Tidak ada animasi shadow.

### 4.5 Pemetaan implementasi

- Tabel 4.2 menjadi sumber ukuran logis di renderer Rust; **nilai `e` dipertahankan**, bukan 0. Koordinat fisik dihitung dari DPI monitor saat ini.
- Gambar siluet pil dan telinga cekung sebagai geometri/path native yang sama untuk warna, clipping, dan hit-test. Bibir 6 px digambar di dalamnya; tidak ada CSS, SVG, atau pseudo-element runtime.
- Surface di luar siluet harus benar-benar transparan. Region HWND boleh dipakai sebagai pembatas kasar, tetapi persegi panjang saja **tidak** membuktikan transparansi piksel atau ketepatan hit-test pada lengkung.
- Perubahan ukuran dipusatkan secara atomik di monitor aktif; animasi tidak boleh memperlihatkan surface persegi panjang atau memotong telinga. Sudut transparan tidak menerima klik.
- Jangan menyalin `set_notch_size` Tauri sebagai API akhir; logika ukuran/hover/region dipindahkan ke modul jendela native Rust.

---

## 5. Warna

### 5.1 Token

```text
shell          #0B0A09  hitam hangat, warna utama
shell-deep     #050505  bibir, area tenggelam
shell-raised   #171512  input, kontrol sekunder
ink            #F5E9D7  teks utama
ink-2          #F5E9D7 / alpha 0,72
ink-3          #F5E9D7 / alpha 0,56
ink-disabled   #F5E9D7 / alpha 0,36
line           #F5E9D7 / alpha 0,14
line-strong    #F5E9D7 / alpha 0,24
brass          #E6B46A / alpha 0,38
accent         #E07A52  terakota
accent-strong  #F08A60
accent-soft    #E07A52 / alpha 0,16
accent-ink     #2A120B
honey          #E9B45F  peringatan, sorotan
moss           #9DB08B  berhasil, mengisi
water          #86A9B8  air
danger         #E08A7E  gagal, hapus
focus          #F2C879  indikator fokus
paper          #F1E4CF  Settings
paper-ink      #241A16
paper-ink-2    #5C4A3D
paper-accent   #A8452B
paper-line     #241A16 / alpha 0,14
paper-danger   #9B3B2C
```

Nama token di dokumen adalah bahasa desain, **bukan variabel CSS yang harus dibuat**. Renderer native menyimpan warna dalam tipe Rust, mengonversi sRGB/alpha sesuai API gambar, dan memakai premultiplied alpha untuk surface transparan. Nilai visual tidak berubah karena pergantian teknologi.

### 5.2 Kontras terukur

| Pasangan | Rasio | Dipakai untuk |
|---|---:|---|
| `--ink` / `--shell` | 16,50:1 | Teks utama |
| `--ink-2` / `--shell` | 8,69:1 | Teks sekunder |
| `--ink-3` / `--shell` | 5,56:1 | Meta 11 px, label non-aktif |
| `--accent` / `--shell` | 6,66:1 | Aksen teks, garis aktif |
| `--honey` / `--shell` | 10,51:1 | Peringatan |
| `--moss` / `--shell` | 8,49:1 | Berhasil, mengisi |
| `--water` / `--shell` | 7,89:1 | Data air |
| `--danger` / `--shell` | 7,64:1 | Gagal |
| `--paper-ink` / `--paper` | 13,56:1 | Teks Settings |
| `--paper-ink-2` / `--paper` | 6,69:1 | Teks sekunder Settings |
| `--paper-accent` / `--paper` | 4,71:1 | Aksen Settings |

`--ink-disabled` hanya untuk kontrol non-aktif, bukan teks informatif. Jangan memakai abu-abu netral; semua teks sekunder ditint dari warna shell.

### 5.3 Aturan warna

- Terakota adalah **satu-satunya** warna aksi. Jangan memakai terakota untuk dekorasi.
- Moss hanya untuk berhasil/mengisi; honey hanya untuk peringatan/sisa waktu; water hanya untuk data air; danger hanya untuk gagal/hapus.
- Jangan mengandalkan warna saja: sertakan label, ikon, atau angka.
- Tidak ada gradient. Satu-satunya peralihan tonal adalah shadow dan garis hairline.
- Warna cover album boleh muncul sebagai **stempel 2 px** di tepi art atau titik 3 px, bukan sebagai latar seluruh notch.

---

## 6. Tipografi

### 6.1 Keluarga font

- **Fraunces** (variable, OFL): waktu, judul halaman, judul lagu, lirik. Axis `opsz`, `wght`, `SOFT 40`, `WONK 0`.
- **Hanken Grotesk** (variable, OFL): semua UI, label, metadata, angka timer.
- Fallback: `Georgia, "Times New Roman", serif` dan `"Segoe UI Variable", "Segoe UI", sans-serif`.
- Font di-bundle lokal di `static/fonts/` (subset Latin), di-preload, tidak pernah diambil dari Google Fonts saat runtime.
- Sertakan lisensi OFL di `static/fonts/OFL.txt`.

### 6.2 Skala

| Token | Ukuran / line-height | Berat | Font | Dipakai |
|---|---|---:|---|---|
| `display` | 36 / 38 | 380 | Fraunces | Jam Beranda, waktu Fokus |
| `title-lg` | 18 / 22 | 450 | Fraunces | Judul halaman |
| `song` | 17 / 20 | 480 | Fraunces | Judul lagu di panel |
| `body` | 12,5 / 16 | 450 | Hanken | Isi, daftar, tombol |
| `body-strong` | 12,5 / 16 | 600 | Hanken | Judul tugas, judul notifikasi |
| `meta` | 11,5 / 14 | 500 | Hanken | Artis, lokasi, waktu |
| `label` | 11 / 13 | 600 | Hanken | Tab, label kecil, status |
| `micro` | 11 / 13 | 500 | Hanken | Teks minimum; tidak lebih kecil |
| `lyric` | 15 / 27 | 400 | Fraunces | Lirik non-aktif |
| `lyric-active` | 16,5 / 27 | 500 | Fraunces | Lirik aktif |
| `lyric-mini` | 12,5 / 16 | 450 italic | Fraunces | Satu baris lirik di mini |
| `num` | mengikuti konteks | 500 | Hanken tabular | Angka, waktu, persen |

Aturan:

- Tidak ada teks di bawah **11 px**. `micro` adalah lantai, bukan anjuran.
- Uppercase hanya untuk nama aplikasi di notifikasi dan label status 11 px dengan tracking `0.06em`. Navigasi memakai sentence case ("Musik", bukan "MUSIK").
- Angka memakai `font-variant-numeric: tabular-nums lining-nums`.
- Judul lagu maksimal 1 baris di mini, 2 baris di panel. Lirik mini 1 baris. Tidak ada marquee.
- Lirik panel maksimal 5 baris terlihat; baris aktif 2 px lebih besar dan lebih berat, bukan warna neon.
- Jangan memakai Fraunces di bawah 12,5 px kecuali `lyric-mini`.

### 6.3 Mengapa bukan system font lagi

System font membuat Ghyna terasa seperti kontrol Windows. Fraunces memberi suara editorial yang hangat; Hanken menjaga keterbacaan di ukuran kecil. Kombinasi ini langsung membedakan Ghyna dari Dynamic Island dan dari Nusa, tanpa bergantung pada efek.

---

## 7. Spasi, radius, ikon

- Grid dasar 4 px. Nilai yang dipakai: 4, 8, 12, 16, 20, 24.
- Padding panel: 14 px atas/bawah, 16 px kiri/kanan.
- Jarak header ke konten: 10 px. Jarak konten ke rel tab: 8 px.
- Rel tab: **delapan** target minimal 32 px tinggi, termasuk Clipboard setelah Rak. Lebar panel 480 px dan hitungan tujuh tab terdahulu tidak lagi final; ukur seluruh label serta panah pada 1× sebelum memilih panel lebih lebar atau rel bergeser. Jangan mengecilkan huruf hanya agar muat.
- Target klik minimum 28 × 28 px; aksi utama 32 × 32 px; gap antar target 8 px.
- Radius:
  - 2 px: garis progres, stempel warna.
  - 4 px: album art kecil, checkbox.
  - 8 px: tombol, input, drop zone.
  - 20–34 px: hanya sudut bawah shell.
- Tidak ada tombol pil. Tombol utama memakai radius 8 px dan label teks.
- Ikon: set inline SVG sendiri, stroke 1,5 px, ukuran 16/18/20 px, ujung membulat. Ikon tidak pernah menjadi satu-satunya label untuk aksi penting.
- Tidak ada emoji, ikon berwarna-warni, atau ikon 3D.
- Tidak ada tekstur di atas teks. Grain opsional maksimal 1,5% hanya di badan; jika mengganggu, hapus.

---

## 8. Arsitektur informasi dan navigasi

### 8.1 Delapan halaman — urutan tetap

Urutan halaman ditetapkan pengguna dari susunan yang sebelumnya ada di dokumen, dengan **Clipboard setelah Rak**:

1. **Kini** — waktu dan informasi yang relevan saat ini.
2. **Musik** — pemutar dan lirik; mesin lirik Ghyna diadaptasi ke Rust.
3. **Tugas** — daftar tugas.
4. **Fokus** — sesi Pomodoro.
5. **Air** — catatan minum.
6. **Rak** — shelf file.
7. **Clipboard** — riwayat salinan teks/gambar dan aksi salin ulang.
8. **Notif** — notifikasi.

Semua halaman dapat dijangkau. Nusa menjadi referensi konsep interaksi, bukan sumber urutan ini atau kewajiban menyalin implementasinya. Clipboard adalah halaman tambahan yang diminta pengguna, bukan klaim bahwa ada halaman identik di Nusa. Tentukan keadaan kosong/nonaktif tiap halaman dalam rancangan produk baru.

### 8.2 Usulan navigasi berlabel

- Selalu terlihat saat panel terbuka; delapan label dalam urutan §8.1. Nama halaman penuh **Clipboard** boleh ditampilkan sebagai **Klip** di rel sempit, tetapi judul halaman dan nama aksesibelnya tetap "Clipboard".
- Setiap target tab tinggi minimal 32 px. Rancangan lama 7 × 52 px **tidak muat untuk delapan tab** di panel 480 px bersama dua panah; jangan mengecilkan font atau target untuk memaksanya. Pilihan utama: perlebar panel hingga semua label dan panah muat pada 1×, dengan batas lebar layar pada monitor kecil. Bila tidak muat, rel tab dapat bergeser horizontal dengan indikator arah yang jelas dan akses keyboard; konten daftar/lirik tidak boleh ikut bergeser.
- Aktif: tinta 100%, berat 600, underline terakota 2 px di bawah label.
- Tidak aktif: `--ink-3`, berat 500. Hover: latar `--accent-soft`, radius 6 px.
- Fokus keyboard: ring 2 px `--focus` dengan offset 2 px.
- Tidak ada titik pager atau indikator halaman mengambang.
- Panah samping tetap ada sebagai jalur kedua: area minimal 24 × 32 px di kiri/kanan rel; opacity 0 saat kursor jauh, muncul 120 ms saat kursor berada di area panah atau saat rel menerima fokus keyboard. Panah tidak mengubah lebar panel.
- Panah memakai chevron 16 px dengan nama aksesibel UI Automation "Halaman sebelumnya" / "Halaman berikutnya". Saat kursor di luar area panah, panah tidak terlihat; tab tetap menjadi navigasi utama.
- Klik tab langsung pindah. Arrow kiri/kanan saat rel fokus memindahkan tab. Home/End ke ujung.
- Aturan scroll **dirancang ulang**, bukan dipindahkan dari Ghyna. Gestur berpindah halaman tidak boleh merebut scroll daftar/lirik atau pengaturan volume tanpa isyarat yang jelas. Putuskan lewat prototype delapan halaman dan uji input mouse/touchpad.

### 8.3 Membuka dan menutup — usulan untuk prototype

- Hover 120 ms membuka panel ke halaman yang sesuai isi: mata → Kini, musik → Musik, timer → Fokus, notifikasi → Notif.
- Kursor menjauh 260 ms menutup, kecuali ada fokus keyboard, drag aktif, atau peek sedang di-hover.
- Klik di dalam panel tidak menutup. Esc menutup; jika sedang di lirik, Esc kembali ke Pemutar.
- **Pin tidak dibawa** sesuai keputusan pengguna. Tidak ada scrim; area di luar notch tetap click-through.
- Panel tidak pernah merebut fokus kecuali saat pengguna mengetik di input.

### 8.4 Prioritas isi mini — usulan, bukan paritas Ghyna

Hanya satu isi utama. Urutan dari atas:

1. Panggilan aktif (fitur yang sudah ada; mini 280 × 48).
2. Timer fokus berjalan (time-sensitive).
3. Notifikasi/peek sistem (sementara, antre).
4. Musik (lirik jika ada, lalu judul/artis).
5. Mengisi baterai (indikator di plinth, bukan pengganti isi).
6. Mata / idle.

Catatan:

- Notifikasi/peek selalu **sementara** dan tidak menumpuk lebih dari satu.
- Saat timer dan musik bersamaan, timer memimpin; musik tetap berjalan dan ditandai titik terakota 3 px di ujung kanan. Klik mini membuka Fokus; kontrol musik ada di halaman Musik.
- Saat musik dijeda lebih dari 30 detik, mini kembali ke mata dengan titik jeda 3 px di plinth. Memutar lagi mengembalikan mini.
- Indikator mikrofon/kamera berupa titik 4 px di ujung kanan; tidak pernah menggantikan isi. Maksimal dua titik.

---

## 9. Keadaan

### 9.1 Idle (cuaca/jam → mata)

**Ukuran usulan:** 168 × 38. **Konsep wajib:** mata idle bereaksi terhadap kursor dan mempunyai keadaan tenang/tidur. Urutan jam → mata → tidur dan durasi di bawah adalah rancangan visual terdahulu; uji kembali sebagai perilaku aplikasi baru, bukan kewajiban meniru Ghyna.

- **0–6 detik (jam):** cuaca di kiri (ikon 14 px + suhu 11 px), jam di tengah (Fraunces 16 px tabular), persen baterai di kanan (11 px; danger jika ≤15%). Saat mengisi, persen baterai di kiri dan ikon baterai moss 14 px di kanan, dengan jam di tengah.
- **Setelah 6 detik (mata):** cuaca dan jam crossfade 120 ms ke dua mata. Persen baterai dan ikon mengisi tetap terlihat saat charging.
- **Setelah 30 detik (tidur, usulan):** kelopak turun dan napas melambat 4,5 detik; tidak ada "Z". Tentukan kembali apakah musik/video menunda tidur dalam state machine baru.
- Mata: bentuk lozenge parchment 10 × 14 px, pupil espresso 3,5 px, jarak antar mata 12 px. Tanpa mulut, alis, atau kilau.
- Saat diam: pupil di tengah. Berkedip setiap 4,5–7 detik: menutup 80 ms, membuka 110 ms. Saat tertutup, tersisa garis 2 px.
- Kursor dalam radius 250 px: pupil bergeser maksimal 1,5 px ke arah kursor, easing 140 ms, maksimal 30 fps; berhenti saat kursor diam.
- Hover: mata melebar 1 px dan pupil melihat ke atas; hover 120 ms membuka panel Kini.
- Aktivitas baru membangunkan mata; setelah 6 detik kembali ke mata. Klik di mana saja membuka Kini. Fokus keyboard juga membuka Kini.
- Saat mengisi baterai: plinth terisi moss sesuai persen; ikon baterai 14 px di kanan, bukan bolt hijau. Saat penuh, garis moss penuh dan berhenti.
- Saat mikrofon/kamera dipakai: titik 4 px di ujung kanan (mic terakota, kamera water), dengan tooltip.
- Label aksesibilitas saat jam: "Ghyna, cuaca 24 derajat, pukul 09.41, baterai 80 persen. Klik untuk membuka." Saat mata: "Ghyna, diam. Klik untuk membuka."

### 9.2 Mini musik

**Ukuran:** 300 × 48. **Isi:** art 30 × 30, judul 12,5 px, artis 11 px, tombol play/pause 28 px; progres di plinth.

```
[art 30]  Sailor Song              [pause]
          Gigi Perez
          ─────────●──────────────
```

- Art: radius 4 px, border 1 px `--line`; jika tidak ada art, kotak netral dengan glyph "tanpa sampul" 14 px, bukan huruf lagu.
- Judul 1 baris, `body-strong`, ellipsis. Artis 1 baris, `meta`, `--ink-2`.
- Tombol play/pause selalu ada; klik tidak membuka panel. Prev/next hanya di panel.
- Klik area lain membuka halaman Musik.
- Progres: garis 2 px terakota di plinth, inset 8 px; waktu tidak ditampilkan di mini.
- Saat mengisi baterai: garis moss 14 px di ujung kanan plinth, bukan pengganti progres.
- Saat dijeda: tombol play, garis progres 50% opacity; mini bertahan 30 detik lalu kembali ke mata dengan titik jeda 3 px.
- Tidak ada equalizer, piringan berputar, atau animasi kontinu.

### 9.3 Mini lirik

**Ukuran:** 380 × 48. **Susunan tetap seperti mini lirik Ghyna sekarang:** kiri sampul musik, tengah **satu baris lirik**, kanan visualizer. Judul/artis tidak ditumpuk di atas lirik. Warna, tipografi, bentuk sampul, dan bentuk visualizer mengikuti bahasa visual baru tanpa mengubah fungsi.

- Sampul di kiri tetap menunjukkan progres pemutaran melingkar seperti sekarang; jika artwork tidak ada, gunakan sampul netral, bukan data lagu rekaan.
- Tengah menampilkan baris yang sedang dinyanyikan. Jika tersedia penanda waktu per kata, sorot kata berjalan seperti Ghyna sekarang; jika hanya tersedia waktu per baris, ganti pada batas baris. Tidak tampilkan baris sebelumnya/berikutnya.
- Saat jeda instrumental, lirik tidak tersedia, musik dijeda, atau baris terakhir selesai, jangan membekukan lirik lama: tampilkan **jam** sebagai fallback, sesuai perilaku Ghyna saat ini. Jangan menggantinya dengan judul atau artis.
- Visualizer di kanan tetap lima batang simetris; saat musik aktif merespons level audio yang tersedia, saat berhenti menjadi diam. Pembaruan mengikuti ritme meter yang ada, bukan animasi kontinu yang membebani idle.
- Lebar tetap 380 px; lirik panjang dipotong secara aman tanpa menggeser sampul atau visualizer. Zona tengah mengambil sisa ruang.
- Progres di bibir/plinth boleh menjadi aksen visual baru, tetapi **bukan pengganti** progres melingkar pada sampul. FigCraft menunjukkan contoh statis; perilaku kata dan visualizer dijabarkan di sini untuk implementasi native.
- **Paritas lirik wajib persis dengan Ghyna saat ini:** pertahankan sumber dan urutan pencarian yang ada (LRCLIB sebagai hasil awal, jalur lirik kaya kata melalui Better Lyrics/QQ, Apple Music–Paxsenix, lrc.red, serta fallback), pencocokan lagu, cache dan kebijakan pembaruannya. Port ke Rust tanpa mengganti penyedia, membuang timing kata, atau mengirim data tambahan di luar alur yang sudah ada.
- Pertahankan cara memilih baris dan kata dari posisi putar, highlight kata yang sudah lewat dan kata aktif beserta efek visual/transisinya, pergantian baris, penanganan jeda instrumental/akhir lagu, dan sinkronisasi dengan pemutaran. Frame FigCraft statis **tidak** membatalkan efek word-by-word Ghyna.

### 9.4 Mini fokus

**Ukuran:** 260 × 48. **Isi:** label "Fokus" 11 px, waktu 18 px tabular, tombol jeda 28 px; progres di plinth.

```
Fokus        24.12        [pause]
──────────────●────────────
```

- Waktu memakai Hanken tabular, bukan Fraunces, agar stabil.
- Saat dijeda: label "Fokus dijeda", tombol play.
- Selesai: peek "Fokus selesai" (lihat 9.6), bukan confetti.
- Saat musik juga berjalan: titik terakota 3 px di ujung kanan; tidak ada kontrol musik di mini.

### 9.5 Mini panggilan

**Ukuran:** 280 × 48. **Isi:** titik moss 6 px, "Panggilan" 11 px, durasi 18 px tabular, tombol mute 28 px.

- Muncul hanya saat panggilan terdeteksi (fitur yang sudah ada).
- Prioritas tertinggi; peek lain menunggu.
- Tidak ada avatar atau emoji.

### 9.6 Peek sistem

Peek adalah keadaan sementara yang menggantikan mini, bukan panel. Satu per satu, antrean maksimal 3.

| Peek | Ukuran | Isi | Aksen | Durasi |
|---|---:|---|---|---:|
| Charging | 340 × 72 | kiri: ikon baterai dan label "Mengisi daya" 12,5/600; kanan: cincin moss berisi angka persentase 11,5, busur mengikuti persentase aktual; estimasi waktu hanya bila benar-benar tersedia | moss | 3,2 s |
| Unplugged | 340 × 72 | kiri: ikon baterai, "Adaptor dicabut", "Sisa daya"; kanan: cincin persentase berisi angka aktual, mis. 34% | moss; danger jika <20% | 3,2 s |
| Volume | 300 × 64 | ikon speaker 18, satu bar **horizontal** mendatar seperti `___________` (track redup + isian terakota sesuai persentase), bukan titik/kotak atau `||||||`; angka "38" 12,5 tabular sebagai nilai tepat | terakota | 2,6 s |
| Mute | 300 × 64 | ikon speaker-off 18, "Senyap", bar horizontal redup tanpa isian aktif; jangan menghapus level volume tersimpan | ink-3 | 2,6 s |
| Brightness | 300 × 64 | ikon matahari 18, satu bar horizontal mendatar (track redup + isian honey sesuai level), angka "60" sebagai nilai tepat; tidak memakai 12 tick | honey | 2,6 s |
| Caps Lock | 300 × 64 | "Caps Lock" 12,5/600, "Aktif" atau "Tidak aktif" 11,5; susunan sama, indikator redup saat mati | honey/ink-3 | 2,6 s |
| Wi-Fi / koneksi | 340 × 72 | ikon Wi-Fi 20; "Koneksi terputus" ketika internet tidak ada (jangan menyatakan radio Wi-Fi mati tanpa bukti), "Wi-Fi tersambung" atau "Internet tersambung" sesuai profil Windows; nama jaringan 11,5 hanya bila benar-benar tersedia saat tersambung, bukan nama lama | danger/moss | 3,2 s |
| Bluetooth | 340 × 72 | susunan status koneksi yang sama dengan Wi-Fi, ikon Bluetooth dan teks sesuai keadaan nyata; tidak perlu frame tersendiri | danger/moss | 3,2 s |
| Headphone | 340 × 72 | ikon headphone 20, status tersambung dan nama perangkat yang tersedia; angka baterai hanya bila perangkat melaporkannya, jangan mengarang "80%" | moss | 3,2 s |
| Screenshot | 360 × 96 | thumbnail gambar 64 × 44, "Screenshot tersimpan", nama file satu baris dengan ellipsis, tombol "Buka" dan "Lihat di folder"; klik thumbnail juga membuka gambar; tanpa waktu atau tombol Simpan yang tidak ada di Ghyna | terakota | 8 s |
| Timer selesai | 340 × 72 | "Fokus selesai", "Istirahat 5 menit", tombol "Mulai istirahat" | terakota | 8 s |

Aturan:

- Hover/fokus menghentikan hitung mundur; meninggalkan peek melanjutkan sisa waktu.
- Garis sisa waktu di plinth 2 px honey, menyusut dari kanan; berhenti saat hover.
- Cincin baterai adalah pengukur statis yang diperbarui ketika persentase berubah, bukan animasi berputar. Busur dimulai di atas, bergerak searah jarum jam hingga nilai 0–100%; jejak penuh redup, busur moss. Persentase tetap tertulis sehingga tidak hanya bergantung pada warna.
- Ikon tidak sendirian: selalu ada label teks.
- Tidak ada slider interaktif di peek volume; ini indikator, bukan pengaturan.
- Jika `prefers-reduced-motion`, masuk/keluar hanya fade 80 ms.
- Jangan menampilkan peek saat pengguna sedang mengetik di notch.

### 9.7 Peek notifikasi

**Ukuran:** 400 × 88. **Isi:** ikon aplikasi 24, nama aplikasi 11/600, judul 12,5/600, isi 11,5 maksimal 2 baris, tombol tutup 24.

- Aksen kiri 2 px terakota; warna aplikasi tidak dipakai sebagai latar.
- Minimum 6 detik; hover/fokus berhenti; klik membuka aplikasi.
- Antrean: tampilkan "+2" kecil di sudut kanan bawah jika ada notifikasi menunggu.
- Tombol tutup menghapus dari Ghyna, bukan dari Windows; tooltip "Hapus dari Ghyna".
- Opsi Settings "Jangan tutup otomatis" membuat peek bertahan sampai ditutup.
- Pengumuman aksesibel yang tidak menyela untuk judul dan nama aplikasi melalui UI Automation.
- Tidak ada suara atau getar.

### 9.8 Shell panel terbuka

**Ukuran:** 480 × 208. **Struktur:** padding 14/16; header 28; konten 96; rel tab 32; plinth 6.

- Header: judul halaman 18 px Fraunces + meta 11 px di kanan; garis terakota 24 × 2 px di bawah judul, bukan full-width.
- Konten: satu area, tanpa kartu bertumpuk.
- Rel tab di bawah; garis pemisah 1 px `--line`.
- Halaman berganti hanya di area konten: lama keluar 6 px + fade 80 ms, baru masuk 6 px + fade 180 ms. Shell, header, dan rel tidak ikut bergerak.
- Tidak ada blur, scale, atau lift saat transisi.
- Fokus keyboard masuk ke tab aktif saat panel dibuka lewat keyboard.

### 9.9 Kini (Beranda)

```
09.41                         Bandung · 24°  [cuaca]
Senin, 30 November
────────────────────  (garis terakota 24 px)
14.30  Rapat tim
[Mic] Mikrofon        [Output] Speaker
```

- Jam 36 px Fraunces, tabular. Tanggal 12,5 px `--ink-2`.
- Cuaca: ikon garis 20 px, suhu 12,5 px, **lokasi eksplisit** 11 px. Tidak ada fallback Jakarta.
- Jika lokasi belum diatur: "Lokasi belum diatur" + tombol "Atur" (membuka Settings). Jangan menampilkan suhu palsu.
- Acara berikutnya: garis vertikal terakota 2 px, waktu 11 px, judul 12,5 px. Jika tidak ada: "Tidak ada acara berikutnya" 11 px `--ink-3`.
- Dua tombol bawah: mikrofon dan output audio, masing-masing 28 px, label teks + ikon 16 px. Nama perangkat dipotong ellipsis.
- Tidak ada grid kartu, tidak ada sapaan "Selamat pagi" yang generik.

### 9.10 Musik

```
[art 80]   Sailor Song
           Gigi Perez · 2024
           ────────●────────  1.42 / 4.05
           [prev] [play 32] [next]   [Lirik]
```

- Art 80 × 80, radius 4 px, border 1 px. Tanpa bayangan glossy.
- Judul 17 px Fraunces; artis 11,5 px; album 11 px `--ink-3`.
- Progres 2 px, track `--line-strong`, fill terakota, thumb 6 px hanya saat hover/fokus. Area klik 12 px.
- Waktu 11 px tabular di kanan.
- Transport: prev/next 28 px ghost, play/pause 32 px kotak radius 8 px terakota dengan ikon `--accent-ink`.
- Tombol "Lirik" 28 px dengan ikon 16 px; membuka halaman Lirik (tab Musik tetap aktif).
- Jika tidak ada musik: empty state (lihat 9.17), bukan judul palsu.
- Jika metadata belum datang: "Sedang diputar" + nama aplikasi jika ada; jangan memalsukan judul/artis.
- Tidak ada equalizer, piringan, atau latar warna cover.

### 9.11 Lirik

**Ukuran:** 560 × 220. **Struktur:** strip atas 36 px; 5 baris lirik; plinth.

```
[art 28] Sailor Song · Gigi Perez              [Pemutar]
  I saw your face in a magazine
▌ And I knew that I had seen you before     (aktif)
  ...
──────────────────────────────────────────
Kini Musik Tugas Fokus Air Rak Notif
```

- Strip atas: art 28, judul 12,5, artis 11, tombol teks "Pemutar" 28 px untuk kembali.
- Lirik: Fraunces 15/27; aktif 16,5/27 berat 500, tinta 100%; non-aktif `--ink-3`; baris aktif ditandai garis vertikal terakota 2 px di kiri.
- 5 baris terlihat; scroll 180 ms; klik baris untuk seek.
- Pertahankan highlight per kata saat data waktunya tersedia, seperti perilaku Ghyna sekarang; jika hanya tersinkron per baris, perbarui di batas baris. Jangan menghilangkan kemampuan yang sudah ada.
- Sumber pencarian, cache, penentuan baris/kata, dan efek lirik panel penuh juga mengikuti paritas yang sama seperti mini lirik pada 9.3. Perubahan tampilan tidak mengubah mesin lirik yang disetujui.
- Instrumental: "Instrumental" + "Bagian ini tidak memiliki lirik."; jangan menampilkan baris terakhir yang beku.
- Tidak ada lirik: "Lirik tidak tersedia" + "Cari lagi"; jangan menampilkan skeleton berkilau.
- Lebar 560 px; baris panjang dipotong/ellipsis; tidak ada resize.

### 9.12 Fokus

```
Fokus                              Fokus 25 mnt
24.12
▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍▍
[Jeda 32] [Lewati]                 [Atur]
```

- Waktu 36 px Fraunces tabular.
- **Ruler**: 25 tick, masing-masing 1 px lebar dengan jarak; tick terlewati terakota, belum `--line-strong`. Ini pengganti cincin.
- Tombol utama "Mulai"/"Jeda" 32 px terakota; "Lewati" ghost 28 px; "Atur" teks 11 px membuka Settings bagian Fokus.
- Mode "Fokus 25 mnt" / "Istirahat 5 mnt" 11 px di kanan header.
- Selesai: peek "Fokus selesai" + "Mulai istirahat"; tidak ada confetti.
- Saat berjalan, mini fokus memimpin; musik tetap berjalan dengan titik penanda.

### 9.13 Air

```
Air                        1,2 dari 2 L    [Atur]
▁ ▃ ▅ ▂ ▇ ▄ █
Sen Sel Rab Kam Jum Sab Min
[250 ml] [500 ml]
```

- 7 bar vertikal 18 × 56 px, gap 8. Hari lalu `--water` 45%; hari ini `--water` 100% + garis target kuningan; hari mendatang hanya track.
- Angka total 12,5 px tabular; target 11 px.
- Tombol "250 ml" 32 px terakota; "500 ml" 28 px ghost; label teks, bukan ikon gelas.
- "Atur" membuka Settings bagian Air.
- Jika fitur dimatikan: "Fitur air dimatikan" + "Aktifkan lagi di Pengaturan"; halaman tetap ada agar tidak menghilang tanpa penjelasan.
- Pengingat: peek "Waktunya minum" + tombol "Sudah" (mencatat 250 ml) dan "Nanti" (menutup, diulang sesuai jadwal). Tidak ada animasi tetesan.

### 9.14 Tugas

```
Tugas                              2 dari 5  [+]
○  Kirim laporan                 09.00
✓  Beli kopi                     —
○  Baca bab 4                    14.30
```

- Baris 30 px; checkbox 20 px radius 4; judul 12,5 px; waktu 11 px; overflow 24 px muncul saat hover/fokus.
- Selesai: checkbox moss, teks `--ink-3` dengan garis coret 1,5 px; tetap di urutan, tidak langsung hilang.
- Tambah: tombol "+" membuka form inline di area konten, bukan modal. Input 28 px, waktu opsional 28 px, "Simpan" 28 px, "Batal" teks. Autofokus hanya setelah klik. Enter menyimpan, Esc membatalkan.
- Validasi: "Tulis tugas dulu." di bawah input, bukan getaran merah.
- Hapus: menu overflow → "Hapus". Rel tab diganti bar Undo 8 detik: "Tugas dihapus. Urungkan" + garis sisa waktu 2 px. Tidak ada modal konfirmasi.
- Pengingat: baris dengan garis kiri honey 2 px saat jatuh tempo; peek muncul.
- Empty: "Belum ada tugas" + "Tambahkan satu tugas untuk hari ini." + input.
- Tidak ada drag-and-drop tugas di v1; tidak ada swipe.

### 9.15 Rak (Shelf)

**Kosong:**

```
Rak                                     0 file
┌ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┐
   Tarik file ke sini
   atau pilih file
└ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┘
```

- Drop zone mengisi area konten 84 px; border dashed 1 px `--brass`, radius 8 px; label 12,5 px; sub 11 px.
- Drag-over: latar `--accent-soft`, border terakota, label "Lepas untuk menyimpan" 12,5/600. **Hanya zona drop** yang berubah, bukan seluruh panel; tidak ada biru-ungu.
- Tombol "Pilih file" 28 px untuk keyboard/tanpa drag.
- Setelah drop: baris file muncul dengan sorotan terakota 600 ms; tidak ada progress upload palsu.
- Baris file: ikon 16, nama 12, ukuran 11, handle drag 16; klik membuka; overflow "Lepas dari rak" dengan Undo 5 detik (file asli tidak dihapus).
- Saat drag keluar: panel tetap terbuka; jangan menutup karena kursor meninggalkan notch.
- Jika rak penuh: "Rak penuh" + "Lepas salah satu file"; jangan diam-diam menolak drop.
- Nama file panjang dipotong; tooltip nama lengkap.

### 9.15a Clipboard (setelah Rak)

- Halaman kedelapan dalam cakupan, **posisi ketujuh** pada rel: tepat setelah Rak dan sebelum Notif. Judul penuh "Clipboard"; label rel boleh "Klip" jika diperlukan untuk keterbacaan.
- Tampilkan riwayat salinan teks/gambar dengan preview yang dibatasi, tipe yang jelas, dan aksi salin ulang. Keadaan kosong: "Belum ada salinan" dengan penjelasan bahwa item muncul setelah pengguna menyalin sesuatu.
- Jangan menampilkan isi sensitif pada peek, log, screenshot contoh, atau telemetry. Tentukan dan uji aturan pengabaian format privat, batas ukuran/jumlah, retensi, dan aksi bersihkan sebelum mengaktifkan pemantauan clipboard. Pengguna harus memahami apakah riwayat hanya di memori atau disimpan; default rancangan adalah **memori saja**, hilang saat aplikasi ditutup.
- Aksi bersihkan memerlukan umpan balik dan kesempatan membatalkan bila memungkinkan; salin ulang harus melaporkan keberhasilan/gagal. Rancangan interaksi dan aksesibilitas halaman ini diuji pada prototype native, **bukan kewajiban menyalin UI Clipboard Ghyna lama**.

### 9.16 Halaman Notif

```
Notifikasi                            3 baru
[WA] WhatsApp   Budi           now    ×
     "Oke, besok jam 9"
[Edge] GitHub   Build failed   2 mnt  ×
...
```

- Baris 40 px; ikon 18; nama aplikasi 11/600; judul 12,5/600; isi 11/14 satu baris; waktu 11; tutup 24.
- 2 baris terlihat di konten 96 px; scroll untuk sisanya.
- Hover: latar `--accent-soft`; tombol tutup muncul.
- Tutup hanya menghapus dari Ghyna; notifikasi asli tetap di Windows. Tooltip menjelaskan.
- Empty: "Tidak ada notifikasi" + "Notifikasi Windows akan muncul di sini."
- Error izin: "Tidak bisa membaca notifikasi" + "Cek izin notifikasi Windows." + "Buka Pengaturan".
- Tidak ada grup kartu per aplikasi; urutan kronologis.

### 9.17 Pengaturan

Settings adalah jendela terpisah 460 × 640, bukan notch. Untuk memperluas dunia "Bara", Settings memakai **kertas**, bukan shell hitam: permukaan `--paper` dengan tinta `--paper-ink`. Ini seperti manual dari instrumen, bukan panel lain.

- Judul "Pengaturan" 24 px Fraunces; subjudul bagian 13/600 Hanken; garis 1 px `--paper-line`.
- Kontrol 36 px; target 44 px; label 12,5; helper 11,5.
- Tombol utama "Simpan perubahan" 36 px `--paper-accent`, teks `--paper`; nonaktif sampai ada perubahan.
- Status jujur:
  - Ada perubahan: "Ada perubahan belum disimpan."
  - Menyimpan: "Menyimpan…"
  - Berhasil: "Tersimpan 14.02" (hanya setelah tulis selesai).
  - Gagal: "Gagal menyimpan. Coba lagi." + tombol "Coba lagi", `role="alert"`.
- Perubahan pengaturan **tidak lagi otomatis disimpan**; pengguna menekan "Simpan perubahan". Tampilkan status berhasil hanya setelah penulisan benar-benar selesai. Perubahan yang belum disimpan tidak boleh hilang diam-diam saat jendela ditutup.
- Bagian: Musik & lirik, Notifikasi, Fokus, Air, Cuaca, Tampilan, Tentang.
- Toggle 36 × 20 dengan thumb 16; label + deskripsi; tidak hanya ikon.
- "Jangan tutup notifikasi otomatis" tersedia untuk aksesibilitas.
- Data tetap lokal; tidak ada telemetry baru.

### 9.18 Empty, error, loading

| Keadaan | Tampilan | Copy | Aksi |
|---|---|---|---|
| Musik kosong | art netral + teks | "Belum ada musik" / "Putar lagu di aplikasi apa pun, lalu kembali ke sini." | — |
| Metadata tertunda | teks | "Sedang diputar" / nama aplikasi | — |
| Lirik memuat | garis indeterminate di plinth | "Mencari lirik…" | — |
| Lirik tidak ada | teks | "Lirik tidak tersedia" / "Coba lagu lain atau cari lagi." | "Cari lagi" |
| Instrumental | teks | "Instrumental" / "Bagian ini tidak memiliki lirik." | — |
| Cuaca memuat | data terakhir + meta | "Memperbarui…" | — |
| Cuaca tanpa lokasi | teks | "Lokasi belum diatur" / "Atur kota agar cuaca akurat." | "Atur" |
| Cuaca gagal | teks | "Cuaca tidak bisa dimuat." / "Terakhir diperbarui 14.02." | "Coba lagi" |
| Tugas kosong | teks | "Belum ada tugas" / "Tambahkan satu tugas untuk hari ini." | input |
| Air mati | teks | "Fitur air dimatikan" / "Aktifkan lagi di Pengaturan." | "Buka Pengaturan" |
| Air kosong | bar kosong | "Belum ada catatan hari ini" / "Tambahkan gelas pertama." | "250 ml" |
| Rak kosong | drop zone | "Rak masih kosong" / "Tarik file ke sini, atau pilih file." | "Pilih file" |
| Rak penuh | teks | "Rak penuh" / "Lepas salah satu file dulu." | daftar |
| Clipboard kosong | teks | "Belum ada salinan" / "Salinan teks atau gambar akan muncul di sini." | — |
| Clipboard tidak tersedia | teks | "Clipboard belum bisa dibaca." / "Coba lagi setelah izin atau akses tersedia." | "Coba lagi" |
| Notif kosong | teks | "Tidak ada notifikasi" / "Notifikasi Windows akan muncul di sini." | — |
| Notif error | teks | "Tidak bisa membaca notifikasi" / "Cek izin notifikasi Windows." | "Buka Pengaturan" |
| Gagal simpan | teks | "Gagal menyimpan. Coba lagi." | "Coba lagi" |
| Offline | teks | "Tidak ada koneksi" / "Coba lagi setelah terhubung." | "Coba lagi" |

Aturan:

- Loading memakai **garis indeterminate 2 px** di plinth, bukan spinner berputar atau skeleton berkilau.
- Jangan pernah menampilkan data contoh seolah-olah data nyata.
- Error menyebut apa yang terjadi dan langkah berikutnya; kode teknis hanya di log.
- Empty state selalu menyebut satu aksi berikutnya, kecuali memang tidak ada aksi.

---

## 10. Copy dan suara

- Bahasa Indonesia, tenang, langsung, tanpa seru. Tidak ada "Yeay", "Oops", "Uh oh", atau emoji.
- Tidak memakai "Anda"; hindari kata ganti bila bisa. Contoh: "Tarik file ke sini", bukan "Anda dapat menarik file ke sini".
- Kata kerja di depan untuk aksi: "Simpan", "Coba lagi", "Atur", "Lepas untuk menyimpan".
- Jujur: "Menyimpan…" bukan "Tersimpan"; "Menunggu info lagu…" bukan judul palsu.
- Angka: format Indonesia (`1.234`, `34%`, `14.30`), tanggal `Senin, 30 Nov`.
- Nama lagu/artis dipertahankan apa adanya; jangan title-case paksa.
- Jangan memakai kata "seamless", "powerful", "elevate", "unleash", "AI-powered", "revolusioner".
- Tooltip menjelaskan ikon yang tidak punya label; teks lengkap untuk nama yang dipotong.

---

## 11. Motion

### 11.1 Token

```css
--motion-fast: 120ms;
--motion-ui: 180ms;
--motion-panel: 240ms;
--ease-enter: cubic-bezier(.22, 1, .36, 1);
--ease-exit: cubic-bezier(.4, 0, 1, 1);
```

### 11.2 Aturan

- **Buka panel:** width/height 240 ms `--ease-enter`; konten fade + 4 px naik 160 ms, delay 40 ms. Tanpa overshoot/pegas.
- **Tutup:** 180 ms `--ease-exit`; konten fade 80 ms.
- **Peek masuk:** 180 ms, translateY -6 → 0 + fade; keluar 140 ms. Auto-dismiss sesuai tabel.
- **Ganti halaman:** hanya area konten; lama 6 px + fade 80 ms, baru 6 px + fade 180 ms. Tanpa blur/scale.
- **Mata:** tutup 80 ms, buka 110 ms; pandangan 140 ms; tidak ada loop saat kursor diam.
- **Lirik:** baris aktif 160 ms; scroll 180 ms; highlight per kata mengikuti penanda waktu yang tersedia tanpa animasi dekoratif kontinu.
- **Progres:** update 1 Hz saat mini, 4 Hz saat panel terlihat; transisi `width 1s linear`. Saat dijeda, berhenti.
- **Hover:** 120 ms masuk, 260 ms keluar; tidak ada bounce.
- **Reduced motion:** semua transisi menjadi fade 80 ms; tidak ada translate, gaze, atau slide. Blink tetap (tidak vestibular) tetapi bisa dimatikan lewat "Kurangi gerakan".
- Tidak ada animasi shadow, blur, filter, atau warna latar terus-menerus.
- Saat jendela tersembunyi/full-screen: hentikan semua timer dan animasi.

---

## 12. Aksesibilitas

- **Kontras:** teks normal ≥ 4,5:1; teks besar ≥ 3:1. Lihat tabel 5.2. Jangan memakai `--ink-3` untuk teks < 11 px.
- **Ukuran teks:** minimum 11 px; body 12,5 px; tidak ada pengecualian untuk "estetika".
- **Target:** minimum 28 × 28 px; aksi utama 32 × 32 px; gap 8 px. Di layar sentuh, prioritaskan 32–44 px.
- **Fokus:** ring 2 px `focus` + offset 2 px. Fokus terlihat di semua kontrol, termasuk tab dan baris.
- **Keyboard:** Tab/Shift+Tab; Arrow kiri/kanan di rel tab; Home/End; Enter/Space aktivasi; Esc tutup/kembali; Space play/pause saat kontrol musik fokus; Delete pada tugas membuka Undo.
- **Screen reader:** paparkan pohon aksesibilitas native melalui UI Automation: rel tab, tab terpilih, nama/keadaan tombol, nilai timer dan notifikasi. Uji dengan Narrator; teks terpotong punya tooltip/nama lengkap. Tidak ada ARIA/DOM pada aplikasi akhir.
- **Notifikasi:** hover/fokus menjeda; tombol tutup 24 px; opsi "Jangan tutup otomatis" di Settings; pengumuman UI Automation tidak mengulang isi.
- **Drag:** Rak punya tombol "Pilih file" sebagai alternatif keyboard; drop zone tidak menjadi satu-satunya cara.
- **Warna:** status selalu punya label/ikon/angka; active tab punya underline + berat, bukan hanya warna.
- **Transparansi:** shell opaque; tidak ada teks di atas area transparan.
- **Skala:** uji 100%, 125%, 150%, 200%; tidak boleh terpotong. Panel 480 px pada 200% menjadi 960 px fisik; jika layar sempit, batasi lebar ke 90% lebar kerja monitor dan tata ulang konten tanpa mengecilkan teks di bawah 11 px.
- **Reduced transparency / forced colors:** sediakan fallback border 1 px dan system colors; shadow boleh hilang.
- **Tidak merebut fokus:** hanya input yang meminta fokus setelah klik; Esc mengembalikan fokus ke aplikasi sebelumnya.

---

## 13. Performa

Anggaran (satu core, seluruh proses Ghyna native; ukur ulang setelah migrasi):

- Idle: ≤ 1,5%. Tidak ada loop gambar terus-menerus; hanya timer blink dan event mouse.
- Mini musik: ≤ 3%. Tanpa equalizer; progres 1 Hz.
- Panel terbuka: ≤ 6%. Transisi properti native; tidak ada blur/filter.
- Lirik: ≤ 6%; update per baris, bukan per frame.
- Tidak ada efek blur, surface kaca, kanvas HTML, atau animasi gradien.
- Tidak ada polling baru. Gunakan event Windows yang sudah ada.
- Saat jendela tersembunyi/full-screen: semua timer berhenti; tidak ada gambar.
- Font disertakan lokal dan dimuat melalui DirectWrite; tidak ada request jaringan.
- Animasi hanya transform/opacity bila memungkinkan; ukuran panel berubah hanya saat buka/tutup (240 ms), dengan komposisi dan hit-test tersinkron.
- Ukuran tetap per keadaan mencegah resize berulang dan layout thrash.
- Ukur ulang setelah implementasi; jika idle > 1,5%, matikan blink saat tidak ada kursor dan kurangi gaze.

---

## 14. Larangan (anti-slop)

Jangan, dalam frame FigCraft maupun implementasi:

1. Kaca, blur, panel isi transparan, glow, halo, neon. Area **di luar** pil tetap harus transparan sempurna.
2. Gradient dekoratif, mesh ungu-biru, orbit, HUD sci-fi, "AI sparkle".
3. Menyalin material Dynamic Island: kaca, blur, glow, aksen mint, cincin dekoratif. Cincin progres sampul dan baterai yang menyampaikan nilai adalah pengecualian. Siluet pil dengan telinga cekung adalah bentuk Ghyna sendiri dan tetap dipakai.
4. Menyalin Nusa: tint biru-ungu saat drag, tampilan persis cincin baterainya, slider volume, titik pager. Prinsip cincin persentase fungsional boleh dipakai dengan desain Ghyna sendiri.
5. Titik navigasi tanpa label; ikon tanpa label untuk aksi penting.
6. Teks 9–10 px; abu-abu netral berkontras rendah.
7. Data palsu, judul contoh, progress palsu, "Tersimpan" sebelum tulis selesai.
8. Modal untuk hapus tugas; hapus tanpa Undo.
9. Emoji, maskot bermulut, pipi merona, sparkles, confetti.
10. Bounce, pegas berlebih, marquee, shimmer, skeleton berkilau.
11. Kartu bertumpuk, bento grid, tiga kolom fitur, hero center, CTA pil di mana-mana.
12. Tekstur di atas teks; badge vintage; letterpress; slogan "crafted".
13. Animasi dekoratif saat idle; equalizer/cincin yang berputar terus tanpa fungsi. Visualizer audio, progres sampul mini lirik, dan cincin persentase baterai adalah pengecualian fungsional.
14. Copy "seamless", "powerful", "elevate", "unleash", "revolusioner".
15. Menambah fitur AI, Ghybot, atau speech-to-text yang sudah dibatalkan.

---

## 15. Arsip FigCraft (tahap dihentikan)

Frame yang sudah digambar berada di `Ghyna-Bara.figcraft`, bukan `Ghyna-Orbit-Concept.figcraft`. **Pengguna menghentikan kelanjutan FigCraft dan memilih langsung merencanakan build Rust native.** Rincian di bawah adalah arsip proses terdahulu, bukan prasyarat atau antrean pekerjaan baru. Frame yang belum dibuat—termasuk Clipboard—dirancang dan divalidasi saat implementasi secara bertahap.

- Setiap keadaan digambar pada **4× ukuran logis** agar detail terbaca, dengan label ukuran asli.
- Sertakan **satu frame 1×** untuk IDLE dan mini agar proporsi di layar nyata bisa dinilai.
- Latar frame: strip netral gelap `#141414` dan terang `#E8E2D6` di belakang notch, bukan wallpaper ramai.
- Setiap frame diberi catatan: nama keadaan, ukuran asli, token warna, target klik, dan satu kalimat perilaku.
- Jangan membuat moodboard besar. Satu keadaan, satu fokus, satu kesempatan untuk berhenti.
- Variasi status yang hanya mengganti ikon/nama tanpa mengubah susunan atau interaksi cukup dicatat di dokumen; tidak perlu frame FigCraft tersendiri. Keadaan dengan struktur atau aksi berbeda tetap ditinjau satu per satu.

Urutan tahap terdahulu (historis, tidak perlu dilanjutkan):

1. **IDLE** — keadaan jam (cuaca + jam + baterai) → mata setelah 6 detik → mata tidur setelah 30 detik; blink, hover/gaze; 4× + 1×. **Berhenti.**
2. **MINI MUSIK** — art/title/artist/play, progress; paused dan kembali ke mata setelah >30 detik. **Arah FigCraft 4× dan 1× disetujui; geometri implementasi tetap mengikuti dokumen ini, bukan menyalin artefak mock.**
3. **MINI LIRIK** — sampul kiri, lirik/jam tengah, visualizer kanan; sumber, word-by-word, dan efek lirik sama seperti Ghyna. **Arah FigCraft 4× dan 1× disetujui.**
4. **PEEK SISTEM** — charging, unplugged, volume, mute, brightness, caps, wifi, headphone, screenshot; gambar dan tinjau satu keadaan yang benar-benar berbeda per tahap. **Charging sudah digambar; koreksi akhir menempatkan cincin baterai di kanan hanya dalam `design.md` (frame charging lama belum diperbarui atas permintaan pengguna). Unplugged sudah digambar dengan cincin di kanan. Volume disetujui dengan koreksi indikator menjadi satu bar horizontal (mock volume lama masih bar tegak). Mute dan Brightness disetujui. Caps Lock mati, Wi-Fi tersambung, Bluetooth, dan Headphone tidak perlu frame tambahan bila hanya ikon/nama/status yang berganti; pola status yang sudah digambar menjadi acuan. Screenshot sudah digambar dengan thumbnail sintetis, bukan screenshot pribadi, dan aksi Buka/Lihat di folder pada 4× dan 1×; menunggu tinjauan pengguna.**
5. **PEEK NOTIFIKASI** — contoh sintetis, tombol tutup, antrean +2, dan hover; **frame 4× dan 1× sudah digambar, menunggu tinjauan pengguna.**
6. **SHELL + KINI** — header, rel tab, jam/cuaca/acara.
7. **MUSIK** — panel penuh.
8. **LIRIK** — tersedia, instrumental, tidak tersedia.
9. **FOKUS** — siap, berjalan, selesai.
10. **AIR** — kosong, aktif, mati.
11. **TUGAS** — kosong, daftar, form, Undo.
12. **RAK** — kosong, drag-over, terisi.
13. **CLIPBOARD** — kosong, teks/gambar, salin ulang, bersihkan; belum dibuat di FigCraft.
14. **NOTIF** — kosong, daftar, error.
15. **SETTINGS** — kertas, status simpan jujur.
16. **MATRIKS EMPTY/ERROR** — semua keadaan 9.18.

Ketika build native dimulai, verifikasi visual dan perilaku tetap dilakukan pada setiap keadaan; jangan menganggap frame arsip sebagai persetujuan untuk delapan halaman atau alur produk baru.

### Verifikasi tiap frame

- Teks ≥ 11 px; kontras ≥ 4,5:1.
- Target ≥ 28 px; focus ring terlihat.
- Tidak ada clipping; judul panjang memakai ellipsis.
- Di wallpaper terang dan gelap, tepi notch tetap terbaca.
- Tidak ada elemen yang melanggar daftar 14.
- Pada 1×, notch terasa kecil dan tenang, bukan seperti panel dashboard.

---

## 16. Keputusan dan batas persetujuan

Keputusan terbaru mengoreksi arahan lama yang meminta seluruh perilaku sama dengan Ghyna. **Hanya mata idle dan mesin lirik** yang mengambil konsep/implementasi Ghyna untuk disesuaikan; delapan halaman serta interaksi lain adalah produk baru. Arah warna/font/detail visual masih usulan untuk dinilai.

1. **Arah "Bara"** — pil hitam matte, terakota, kuningan, Fraunces + Hanken; tanpa kaca/glow.  
   *Status: perlu konfirmasi setelah membaca 2.0.*
2. **Idle** — pertahankan konsep mata interaktif Ghyna dan sesuaikan pada aplikasi baru; alur jam → mata → tidur di §9.1 adalah prototype yang dapat direvisi.  
   *Status: mata interaktif wajib; durasi dan keadaan pendamping belum dikunci.*
3. **Panel** — 480 × 208 adalah ukuran mock terdahulu; boleh diperlebar agar delapan tab, teks, panah, dan target benar-benar muat.  
   *Status: panel lebih besar diizinkan; dimensi akhir ditentukan setelah uji 1×.*
4. **Navigasi 8 tab berlabel** — Kini/Musik/Tugas/Fokus/Air/Rak/Clipboard/Notif; titik pager dihapus; panah samping hanya muncul saat kursor di area panah.  
   *Status: urutan ditetapkan pengguna; detail rel masih diuji.*
5. **Prioritas timer > musik** — timer memimpin mini; musik tetap berjalan dengan titik penanda.  
   *Status: disetujui.*
6. **Settings** — gunakan tombol "Simpan perubahan" alih-alih simpan otomatis; status simpan harus jujur.  
   *Status: disetujui.*
7. **Delapan halaman** — kedelapan halaman dapat dijangkau; Clipboard tepat setelah Rak.  
   *Status: cakupan dan urutan ditetapkan; keadaan nonaktif tiap halaman dirancang kemudian.*
8. **Scroll** — tidak wajib mengikuti aturan Ghyna; rancang ulang agar tidak bentrok dengan daftar, lirik, dan kontrol sistem.  
   *Status: menunggu uji prototype.*
9. **Musik jeda** — setelah dijeda lebih dari 30 detik, mini kembali ke mata dengan penanda jeda; memutar lagi mengembalikan mini.  
   *Status: disetujui.*
10. **Pin** — hilangkan fungsi tekan lama untuk mengunci panel terbuka beserta indikatornya.  
     *Status: pengguna menyatakan tidak membutuhkan pin.*
11. **Renderer** — aplikasi baru Windows native Rust, Direct2D/DirectComposition; tanpa Tauri/WebView2/Svelte/JavaScript.  
     *Status: diminta; proyek baru dipisahkan secara fisik dari folder/source Ghyna lama.*
12. **Referensi produk** — Nusa memberi pelajaran tentang keadaan dan interaksi; urutan delapan halaman ditetapkan pengguna, bukan disalin dari Nusa.  
     *Status: dikoreksi pengguna.*

FigCraft dihentikan atas permintaan pengguna; tidak ada kewajiban membuat frame berikutnya sebelum build. Frame IDLE/MINI MUSIK/MINI LIRIK dan beberapa peek hanya referensi visual parsial. Frame charging terdahulu masih menaruh cincin baterai di kiri, sedangkan spesifikasi terkini di kanan; mock volume terdahulu memakai bar tegak, sedangkan spesifikasi memakai bar mendatar. Mesin lirik yang disetujui tidak boleh kehilangan sumber, timing kata, atau efek saat port native.

---

## 17. Arsitektur native Rust dan bukti transparansi

### 17.1 Sasaran dan batas

- Aplikasi akhir **sepenuhnya Rust pada sisi aplikasi**: HWND/message loop Win32, renderer Direct2D + DirectComposition, teks DirectWrite, integrasi Windows dan model keadaan Rust. Pemanggilan API Windows melalui binding Rust; DLL sistem Windows tetap digunakan. Tidak ada runtime Tauri, WebView2, browser, Svelte, CSS, atau JavaScript.
- Frame FigCraft yang sudah ada adalah **referensi visual parsial**, bukan UI runtime; tahap FigCraft selanjutnya dihentikan atas permintaan pengguna.
- Aplikasi baru berada di **folder proyek, identitas proses/installer, dan lokasi data terpisah** dari Ghyna lama. Jangan migrasikan atau ubah data pengguna/rahasia tanpa rencana migrasi, backup, dan persetujuan. Ghybot dan speech-to-text tetap dibatalkan.
- Port/adaptasi hanya sistem mata idle dan mesin lirik Ghyna yang disepakati. Modul Rust lama boleh dikaji sebagai referensi teknis, tetapi fitur/aturan interaksi lainnya tidak otomatis diwariskan; implementasi delapan halaman ditentukan spesifikasi produk baru.

### 17.2 Jendela dan komposisi

- Buat top-level HWND tanpa dekorasi, selalu di atas, tidak muncul di taskbar, dan tidak mengambil fokus kecuali pengguna mengaktifkan input. Uji DPI per monitor, posisi monitor aktif, perubahan resolusi, full-screen, dan multi-monitor sebagai syarat kualitas produk baru, bukan paritas perilaku Ghyna.
- Bangun target DirectComposition dan surface dengan kanal alpha yang terdefinisi; gambar dengan Direct2D/DirectWrite. **Premultiplied alpha:** di luar siluet `alpha = 0`, badan pil hitam `alpha = 1`. Jangan menambahkan acrylic, blur-behind, Mica, atau backdrop sistem ke jendela notch.
- Path pil dengan telinga cekung adalah satu sumber geometri untuk isi, clip, batas klik, dan animasi ukuran. Region HWND hanya pembatas tambahan bila dibutuhkan; region persegi panjang saja tidak cukup. Mouse yang berada di area transparan harus melewati notch ke aplikasi di belakangnya.
- Hindari surface besar yang tetap terlihat setelah panel menutup. Resize, clip, hit-test, dan commit komposisi harus bergerak bersama tanpa satu frame persegi atau bekas alpha. Urutan presentasi dan pemulihan device-lost wajib diuji, bukan diasumsikan aman.
- Kontrol, teks, daftar scroll, drag/drop Rak, Clipboard, input Settings/Tugas, tray/menu, dan dialog aksesibilitas memerlukan implementasi native sesuai alur produk baru. Navigasi keyboard serta UI Automation menjadi syarat penerimaan, bukan pekerjaan kosmetik terakhir.

### 17.3 Temuan audit dan hipotesis

Pada mesin ini, Nusa 1.3.0 dan Ghyna 1.1.17 sama-sama memakai `WS_EX_NOREDIRECTIONBITMAP`, tidak memakai `WS_EX_LAYERED` pada top-level HWND, dan sama-sama memiliki region **persegi panjang**. Nusa merender melalui Direct2D/DirectComposition native tanpa child window Chromium. Ghyna memakai Tauri/WebView2 dan memiliki beberapa child HWND Chromium seluas surface-nya. Mod Windhawk **Translucent Windows 1.8.2** terinjeksi ke kedua proses; saat diukur, atribut backdrop DWM keduanya bernilai 0. Karena itu **akar kotak samar belum terbukti**: komposisi WebView2 dan interaksi dengan mod adalah hipotesis yang harus diuji. Beralih ke native bukan jaminan otomatis.

### 17.4 Gerbang verifikasi sebelum build penuh

1. Buat **prototipe Rust terpisah** dari source Ghyna: pil hitam bertelinga cekung, mata idle interaktif, hover dan click-through. Jam → mata → tidur boleh diuji sebagai varian, bukan syarat paritas Ghyna. Jangan menyentuh data pengguna.
2. Uji pada komputer ini dengan Windhawk Translucent Windows **tetap aktif**: wallpaper terang/gelap, di atas jendela biasa, panel buka/tutup berulang, transparansi tepi dan area di luar pil, klik pada area transparan, fokus, 100–200% DPI, dan monitor yang tersedia. Bukti lulus: **tidak ada kotak samar**, termasuk saat animasi dan setelah resize.
3. Bila kotak masih muncul, lakukan uji A/B pengecualian proses di Windhawk **hanya setelah izin pengguna**. Jangan mengubah pengaturan Windhawk diam-diam atau mengklaim penyebab sebelum ada pembanding.
4. Bandingkan screenshot **crop notch saja**, hit-test, CPU idle, memori, dan frame timing terhadap Ghyna berjalan. Jangan menyimpan/menyebarkan screenshot desktop penuh yang mungkin memuat data pribadi.
5. Setelah prototipe native lolos, bangun delapan halaman dalam proyek terpisah dan uji alur barunya; uji kesetaraan secara khusus untuk sumber/timing/efek lirik dan konsep mata interaktif. Build lama, installer, dan data Ghyna tidak dihapus atau diganti tanpa keputusan pengguna tersendiri. Tidak ada syarat paritas fitur penuh dengan Ghyna lama.
