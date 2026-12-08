# Panduan Lengkap Chess Coach

> Ringkasan, unduhan, dan screenshot ada di [README](../README.md). Dokumen ini menjelaskan setiap fitur secara rinci.

Aplikasi catur desktop untuk mengasah **serangan dan pertahanan** dengan Stockfish, lalu
menganalisis setiap kesalahanmu dan mengelompokkannya secara **statistik** — supaya kamu tahu
kesalahan apa yang paling sering terjadi dan melatihnya secara terarah.

Fokusnya bukan menghafal variasi, tetapi melatih kepekaan: melihat ancaman, menemukan peluang,
menghitung lebih cepat dan tepat, lalu memilih strategi.

## Fitur

Navigasi di kiri: **Main · Analisis · Belajar · Progres · Arsip · Statistik · Pengaturan**.

| Halaman | Isi |
|---|---|
| **Main** | Pilih level Stockfish (0–20), waktu (1 menit … 30 menit, increment, kustom), warna. Saat bermain: nama pembukaan langsung tampil, daftar langkah, **premove berantai**, **ambil kembali** (Ctrl+Z), petunjuk 2 tahap, peringatan ancaman, komentar pelatih. **Begitu partai selesai, partai langsung masuk Arsip dan layar berubah menjadi papan analisis** (seperti chess.com) dengan tombol **★ Game Review** — review tidak berjalan otomatis. |
| **Analisis** | Papan + bar pemain + bar evaluasi. Panel kanan bertab: **Analisis** (1–10 baris engine dengan skor, nama pembukaan & ide/arah serangannya, pohon variasi, **Pelatih**), **Review** (akurasi, klasifikasi tiap langkah Brilian…Blunder, gelembung pelatih per langkah, momen penting, grafik, 🔁 Coba lagi, Review ulang), **Jelajah** (lanjutan teori dari database pembukaan + statistik Lichess Masters/Lichess opsional). |
| **Pelatih** | *Jelaskan langkah terbaik*, *Kenapa bukan langkah ini?*, dan *Bandingkan X dengan langkah terbaik*: engine menghitung variasi tiap kandidat (searchmoves), lalu setiap langkah 5–10 langkah ke depan dijelaskan (makan/pertukaran/rekapturasi, ancaman baru, ancaman yang ditangkis, pin/skewer, serangan tersingkap, perkembangan, pusat, file terbuka, pion bebas, pukulan pion, perisai raja) dan disimpulkan: selisih peluang menang, balasan lawan yang menghukum, materi di akhir variasi, keamanan raja, aktivitas buah, perkembangan, pelajaran soal rokade. |
| **Belajar** | **Pembukaan**: 3.800+ varian bernama (ECO A00–E99, 150 keluarga) dengan pencarian; 30 keluarga utama punya ide, struktur pion, **arah serangan** tiap sisi, rencana, taktik khas, jebakan, kesalahan umum, dan sumber. Penampil varian menjelaskan setiap langkah, plus **kuis hafalan** dan tombol *Analisis* / *Main dari posisi ini*. **Middlegame & Endgame**: pelajaran langkah-demi-langkah (teks, variasi beranotasi, cari langkah terbaik dengan penilaian engine, perbandingan dua langkah, main melawan Stockfish dari posisi). **Latihan kesalahanku**: drill spaced repetition. |
| **Arsip** | Semua partai, **termasuk yang belum direview**. Filter, cari, buka, review satu/semua (di latar belakang), hapus. Impor dari file PGN, tempel teks, atau **online**: `chess.com NAMA`, `chess.com/member/NAMA`, `lichess NAMA`, `lichess.org/@/NAMA`, tautan partai Lichess, atau URL file .pgn. |
| **Statistik** | Kelemahan utama, serangan vs pertahanan vs strategi, kategori, fase, situasi, buah, tren akurasi, kesalahan terbesar. |
| **Pengaturan** | Stockfish, kecepatan review (Cepat/Standar/Mendalam), jumlah engine paralel, kedalaman pelatih, panjang penjelasan, warna papan, token Lichess, pengguna. |

### Pelatih bertahap (Drill, Analisis, Review, Main)

Petunjuk dibuka satu per satu, jawaban tidak langsung diberikan:
1. **Situasi** — ancaman lawan (panah merah; rencana 2–5 langkah diberi nomor), penjagaanmu (panah hijau), buah yang diserang/kurang terjaga (petak merah).
2. **Strategi** — antisipasi, bertahan, menghindar, balas serang, menyerang, atau memperbaiki posisi, beserta alasannya.
3. **Buah** — petak buah yang perlu digerakkan disorot kuning.
4. **Jawaban** — variasi terbaik bernomor di papan + alasan tiap langkah.

Kalau langkahmu salah, pelatih menunjukkan balasan lawan dan apa yang rusak di papan (penjaga yang pergi, buah yang jadi tak terjaga, ancaman yang diabaikan, materi yang hilang) — tanpa persentase dan tanpa membuka jawaban. Lalu kamu coba lagi.
Di Analisis: tombol **🎯 Latih posisi ini** (baris engine disembunyikan). Di Review: **❓ Kenapa salah? (di papan)** dan **🎯 Cari sendiri**.

### Rapor (v5.5) — menggantikan menu Progres & Statistik

Menu **Rapor** punya empat tab: **Ringkasan**, **Rencana**, **Kesalahan** (isi menu Statistik lama), dan **Perkembangan**.

- **Perkiraan rating** dari partai yang sudah direview (maks. 20 terakhir): gabungan rata-rata kehilangan centipawn (evaluasi dibatasi ±1000) dan persentase blunder (>100 cp). Kalibrasinya ditarik dari dua titik data analisis 336 juta langkah blitz: kelompok 800–899 rata-rata 85,6 cp & 24,6% blunder, kelompok 2800–2899 rata-rata 29,2 cp & 7,3%. Satu partai saja lemah sebagai penduga (R² ≈ 0,05–0,07 di data Lichess), jadi angka selalu disertai rentang yang menyempit seiring jumlah partai. Di Review, baris **Performa setara** menunjukkan perkiraan untuk satu partai itu.
- **Penilaian per fase**: Pembukaan (akurasi 10–12 langkah pertama + hasil per pembukaan), Taktik (kesalahan taktik serius per partai), Strategi (akurasi middlegame), Endgame (akurasi + berapa posisi menang yang berhasil dimenangkan), Keselamatan raja. Setiap fase dibandingkan dengan target rentang ratingmu: **Kuat / Cukup / Perlu latihan**.
- **Simpulan** otomatis: prioritas pertama, pembukaan yang belum menghasilkan, keunggulan yang lepas di endgame, kekuatanmu, dan apa yang perlu berubah untuk naik ke rentang berikutnya.
- **Kurikulum per rentang rating** ada di `assets/content/curriculum.json` (7 rentang: Pemula, Kelas E–A, Expert+). Kelas mengikuti USCF, urutan endgame mengikuti Silman's Complete Endgame Course, tingkat taktik mengikuti Steps Method; target akurasi per fase adalah aturan praktis Chess Coach. Berkas bisa diedit tanpa kompilasi ulang dari kode (di-embed saat build).

### Belajar › Jalur (v5.5)

Halaman pertama Belajar. Empat unit — **Pembukaan** (Sri, Ratu), **Taktik** (Lompa, Kuda), **Strategi** (Dirga, Gajah), **Endgame** (Teguh, Benteng) — berisi pelajaran untuk rentang ratingmu, didahului pelajaran dasar yang belum kamu selesaikan. Unit yang menjadi prioritas di Rapor diberi bingkai. Panel kanan: **antrian perbaikan** (kesalahan lama di drill, titik latihan jatuh tempo, partai belum direview). Kesalahan yang dibiarkan lebih dari seminggu "diambil" Bayang sampai kamu memperbaikinya. **Duel Bayang** = main melawan engine sesuai rentangmu lalu review partainya.

### XP, Bidu, dan karakter (v5.5)

XP hanya datang dari **bukti belajar**: langkah pelajaran benar tanpa bantuan (+10), benar setelah salah = memperbaiki (+6), pelajaran tuntas (+20), kesalahan lama di drill benar tanpa bantuan (+12), menemukan langkah sendiri di Analisis › Latih posisi ini (+10, dengan petunjuk setengahnya), partai direview (+15), titik latihan dipertahankan (+15), catatan analisis pertama di Koleksi (+5). **Main tanpa review tidak memberi XP.** Target harian 60 XP; streak = hari berturut-turut target tercapai. Bidu (pion) maju dari baris 2 ke 8 lalu promosi.

Karakter: **Bidu** (sahabatmu), **Lompa** (taktik), **Dirga** (strategi), **Teguh** (endgame), **Sri** (pembukaan), **Pak Wira** (keselamatan raja), dan **Bayang** (rival). Semua desain orisinal; SVG dibuat oleh `tools/mascots.py` (7 karakter × 9 ekspresi).

### Penjelajah pembukaan (v5.5)

Belajar › Pembukaan dibuka dalam mode **penjelajah posisi** (gaya lichess.org/opening): mainkan langkah di papan atau klik langkah berikutnya. Nama pembukaan muncul setelah posisinya tercapai, lengkap dengan ide dari Sri bila ada. Bar menunjukkan berapa banyak varian bernama yang bercabang dari tiap langkah (ukuran "seberapa teoretis"), kolom kanan = berapa kali langkah itu muncul di partaimu. Tombol: **Ulangi baris ini** (kuis), **Main dari sini**, **Titik latihan**. **Daftar nama ▸** membuka daftar keluarga pembukaan seperti sebelumnya.

### Tur bertahap di papan (v5.5.1)

Membuka keluarga pembukaan (mis. Sicilian Defense) kini memulai **tur bertahap**: penjelasan dipotong per 1–2 kalimat dan dibawakan mentor (Sri untuk ide, Dirga untuk struktur & rencana, Lompa untuk taktik & jebakan, Pak Wira untuk kesalahan umum). Papan mengikuti setiap potongan:
- langkah bernomor di teks (`2.Nf3`, `3.d4 cxd4 4.Nxd4`) dimainkan dan dianimasikan; langkah lawan yang dilewati teks diisi langkah buku yang paling umum (ditandai dalam kurung);
- alternatif yang tidak dipilih (`1...e5` di Sicilian) digambar panah merah di posisi asalnya, berdampingan dengan langkah yang benar-benar dipilih;
- rencana (`f3, Qd2, g4-g5`, `...a6`, rute Kuda `b1-d2-f1-g3`) digambar panah biru (Putih) / oranye (Hitam); rantai pion (`d4-e5`) dan petak penting disorot kuning; "file c" disorot satu kolom.

Tombol **◀ Sebelumnya · ↻ Putar ulang · Lanjut ▶** (atau ← →), chip bagian untuk melompat, dan **📖 Baca semua** untuk teks lengkap + daftar varian. Langkah pelajaran Middlegame & Endgame juga dibawakan mentor sesuai kursusnya.

### Pelajaran interaktif (v5.5)

Notasi di teks pelajaran (langkah seperti `6.cxd4`, `...O-O`, atau petak seperti `c5`) berwarna; arahkan kursor untuk menyorotnya di papan (langkah yang sah di posisi itu digambar sebagai panah), klik untuk menyematkan.

### Koleksi variasi & ujung variasi (v5.5)

Di Analisis › **Engine**: ☆ menyimpan satu baris engine ke Koleksi (posisi, langkah, evaluasi, kedalaman, nama engine), **☆ Simpan n variasi** menyimpan semuanya, **⚑ Titik latihan** menyimpan posisi saat ini, dan ▾ membuka **ujung variasi**: papan kecil posisi terakhir variasi, materi kedua sisi, struktur pion, dan arti evaluasinya. **▶ Telusuri sampai ujung** memainkan seluruh variasi di papan sehingga engine langsung menganalisis posisi ujungnya.

Koleksi bisa dijelajah seperti Jelajah (sumber **Koleksiku**) dan dikelola di **Arsip › Koleksi variasi** (judul, folder, catatan, buka di Analisis, main dari sini).

### Main: Mulai dari & lawan bervariasi (v5.5)

Panel Main kini berupa seksi yang bisa dilipat. **Mulai dari**: posisi awal, **pembukaan** pilihan (cari nama; partai dimulai setelah langkah teorinya), atau **titik latihan** dari Koleksi (dikelompokkan per folder; jatuh tempo ditandai). Hasil latihan dari titik latihan dijadwalkan ulang 1-3-7-14-30 hari. **Pembukaan lawan: Bervariasi** — selama posisi masih ada di buku 3.800 varian, lawan memilih langkah buku secara acak berbobot (level tinggi hanya baris utama), sehingga pembukaan berbeda di setiap partai.

### Progres & Rencana

Rapor › **Rencana** dan **Perkembangan**: target harian (drill/partai/pelajaran), rencana belajar otomatis dari kelemahanmu (kategori, motif, pembukaan dengan hasil terburuk, partai belum direview, area fokus pilihanmu), akurasi per minggu, perubahan per kategori (10 partai terbaru vs 10 sebelumnya), penguasaan drill, progres pelajaran, statistik pembukaanmu, dan menu latihan cepat.

### Kategori & motif kesalahan

Setiap kesalahan diberi **kelas** (seberapa besar: kurang tepat/kesalahan/blunder), **kategori** (kenapa terjadi: 9 kategori dalam 3 kelompok serangan/pertahanan/strategi) dan **motif** (pola konkret: garpu, paku, tusuk sate, serangan tersingkap, penjaga pergi, buah tak terjaga, mat baris belakang, pola mat, promosi, serangan raja, perkembangan terlambat, struktur pion rusak, raja tertahan di tengah, buah pasif). Penjelasan dasarnya ada di halaman Statistik.

### Standar penilaian & ketepatan review (v5)

- **Standar Chess.com (default)**: ambang turun peluang menang 5 / 10 / 20 %; *Blunder* hanya bila
  ada kerugian konkret (materi hilang atau mat paksa) — kalau tidak, cukup *Kesalahan*.
  *Peluang terlewat* = gagal menghukum kesalahan lawan; *Langkah hebat* = satu-satunya langkah bagus
  (selisih ≥ 15 % dari langkah kedua terbaik). Bisa diganti ke standar Lichess (5 / 10 / 15) atau
  ambang kustom di Pengaturan.
- **Dua tahap**: semua posisi dianalisis cepat, lalu posisi kritis (dekat ambang, calon langkah
  hebat/brilian, calon peluang terlewat, pengorbanan) diverifikasi ulang lebih dalam.
- Langkah yang sama dengan pilihan terbaik engine selalu tanpa kerugian; nilai langkah kedua engine
  dipakai langsung bila cocok (tidak ada selisih semu antar-pencarian).
- **Akurasi** memakai rumus Lichess (rata-rata tertimbang volatilitas + rata-rata harmonik).
- Variasi terbaik dan balasan lawan disimpan untuk pelatih dan dokumen ekspor.
- Review lama tetap terbaca. Di Arsip, **↻ Review ulang versi lama (N)** me-review ulang semuanya
  sekaligus di latar belakang.
- **Sesuai rating (gaya chess.com, bawaan aktif):** kerugian diukur dengan kurva peluang menang yang
  lebih landai untuk rating rendah (600 → 0,78×, ≥2500 → 1,0× kecuraman Lichess), sehingga kehilangan
  1 pion dinilai lebih ringan bagi pemula, tapi menggantungkan buah ringan tetap Blunder. Rating dari
  PGN (WhiteElo/BlackElo); untuk partai tanpa rating bisa diisi "Rating saya" di Pengaturan. Ini
  perkiraan — rumus chess.com tertutup. Akurasi tetap memakai rumus Lichess.

Kenapa tetap bisa beda sedikit dari chess.com: model *Expected Points* chess.com bergantung rating,
rumus akurasi CAPS tertutup, dan versi/kedalaman Stockfish serta buku pembukaannya berbeda.

### Jelajah: statistik pembukaan

Database: **Master** (partai master 2200+), **Lichess** (filter kecepatan & rating),
**Pemain Lichess** (partai satu akun Lichess, sebagai Putih/Hitam) — ketiganya online dan butuh
token Lichess gratis — serta **Partai saya** (dari arsipmu sendiri, offline, dengan kolom skormu).
Chess.com tidak menyediakan database pembukaan untuk aplikasi lain. Statistik dimuat otomatis
setiap kali langkah berganti (jeda 0,35 dtk agar tidak membanjiri server), dan posisi yang sudah
pernah dimuat tampil seketika dari cache.

### Tampilan (v5.3)

Semua halaman muat dalam satu layar mulai **1280 × 720** tanpa menggulir halaman; daftar yang
panjang hanya menggulir di dalam kartunya sendiri. Di bawah 1180 px lebar, navigasi kiri menjadi
ikon saja. **Tema gelap / terang** dipilih di bagian atas navigasi kiri atau di Pengaturan →
Permainan & tampilan. Judul memakai Poppins, teks isi Inter.

Tata letak tab Main dan Analisis: papan di tengah, panel kanan berzona —
daftar langkah (tinggi tetap, di Main 10 baris; lebih dari itu digulir di dalam tabel), lalu satu
kartu bertab (**Pelatih / Posisi / Engine / Alat** di Analisis, **Pelatih / Petunjuk** di Main), dan
tombol aksi selalu di dasar panel. Komentar posisi tampil per bagian (Posisi, Ancaman, Peluang,
Plus/minus, Strategi) lewat chip — bukan ditumpuk ke bawah.

### Aturan akhir partai (v5.4)

Di **Analisis → kartu Alat → Aturan akhir partai** (juga di Pengaturan → Permainan & tampilan)
kamu bisa mengatur kapan partai dianggap remis:

- **Pengulangan posisi** — 3 kali (klaim, standar turnamen), 5 kali (otomatis FIDE), atau mati.
  Posisi dihitung sama bila letak buah, giliran, hak rokade, dan en passant sama.
- **Aturan langkah** — 50 langkah (klaim) atau 75 langkah (otomatis) tanpa makan buah dan tanpa
  langkah pion, atau mati.
- **Materi tidak cukup** — remis otomatis bila tidak ada pihak yang bisa memberi mat (Raja vs Raja,
  Raja + Gajah/Kuda vs Raja, Gajah sewarna petak), atau diabaikan.

Skakmat dan pat selalu mengakhiri partai. Aturan ini dipakai di tab Main (partai melawan engine
berhenti dengan hasil remis) dan di papan Analisis (kotak "Partai berakhir"). Sebelum batasnya
tercapai muncul peringatan, mis. "Posisi ini sudah muncul 2 kali".

### Variasi penjelasan: kartu langkah

Penjelasan variasi (Jelaskan langkah terbaik, Bandingkan, Kenapa bukan langkah ini, jawaban
petunjuk/latihan) tampil sebagai **kartu langkah**: satu langkah sekaligus — siapa yang melangkah,
langkahnya, dan alasannya — dengan penanda posisi dan tombol ⏮ ◀ ▶ ⏭. Papan bergerak bersama
kartu. Setelah penjelasan muncul, menekan ▶ / → di papan langsung masuk ke variasinya. Begitu
kembali ke jalur utama (Esc atau tombol hijau) atau pindah ke langkah lain, penjelasan ditutup
supaya fokus kembali ke partai. Setiap penanda posisi juga bisa diklik: Di Analisis/Review variasi masuk sebagai cabang di tabel langkah; di Belajar, Drill dan
Main papan masuk mode pratinjau (✕ Tutup atau Esc untuk kembali; partai tidak berubah).
Selama di variasi, tombol hijau **↩ Kembali ke jalur utama (Esc)** selalu tampil di atas tombol
navigasi bawah: papan kembali ke posisi sebelum masuk variasi.

### Ekspor review ke PDF / Word

Ekspor juga bisa langsung dari **Arsip** (tombol 📄 di partai yang sudah direview).
Di panel Review pilih dulu **Fokus: langkahku / Langkah lawan / Keduanya** (mengatur momen penting di
aplikasi dan isi dokumen), lalu **📄 Ekspor PDF** atau **📝 Ekspor Word**. Halaman pertama berupa
sampul (nama pemain, hasil, pembukaan, akurasi, posisi akhir), halaman berikutnya **kata pengantar**
(cara membaca dokumen), lalu **daftar isi**. Setiap bab besar dimulai di halaman baru; di akhir ada
**Ucapan terima kasih** dan **Tentang Chess Coach** (versi, lisensi, repositori, QRIS dukungan dalam
bingkai). Bab 1 dibuka dengan "Yang harus diperhatikan". Daftar isi: di PDF lengkap dengan nomor halaman, bisa diklik, dan
muncul juga di panel Bookmark; di Word berupa tautan (Ctrl + klik) dan semua judul tampil di
Navigation Pane. Notasi langkah, angka materi, dan kata kunci ancaman/keuntungan ditebalkan dan
diberi warna. Dokumen berwarna berisi kartu ringkasan
(akurasi & jumlah tiap kelas), akurasi per fase, grafik peluang menang, ringkasan pelatih (kelemahan
utama, fase terlemah, pola tersering, titik balik), **momen penting** (diagram sebelum langkah —
dimainkan vs terbaik — dan sesudah langkah dengan balasan lawan bernomor, situasi papan, apa yang
terjadi, variasi yang lebih baik dijelaskan langkah demi langkah, pelajaran), lalu **diagram setiap
langkah** dengan badge klasifikasi dan komentar, dan notasi berwarna.

Dari terminal (tanpa jendela): `chess-coach.exe --export partai.pgn review.pdf --user namakamu`
(`.docx` untuk Word; `--speed 0/1/2` memilih Cepat/Seimbang/Teliti; `--focus 0/1/2` = saya/lawan/keduanya).

### Gambar bidak

Bidak memakai set vektor **cburnett** (Colin M.L. Burnett, GPLv2+ — set bawaan Lichess) di
`assets/pieces/`, dirender dengan resvg. Gajah punya mitra dengan celah sehingga jelas beda dari pion.

### Kecepatan Game Review

Review menjalankan beberapa Stockfish sekaligus (default: jumlah inti CPU − 1, maks 8) dengan batas
kedalaman + waktu per posisi. Pengukuran pada partai 70 ply (mesin 2 inti): versi lama 9,1 dtk →
2 engine paralel 5,5 dtk → preset *Cepat* 2,4 dtk. Di PC dengan lebih banyak inti hasilnya lebih cepat lagi.

### Konten yang bisa ditambah tanpa kompilasi ulang

Taruh file `*.json` di `%APPDATA%\ChessCoach\content\` dengan format yang sama seperti
`assets/content/openings.json` (pengetahuan keluarga pembukaan) atau `assets/content/lessons.json`
(kursus). Langkah pelajaran: `text`, `line` (langkah UCI + catatan), `find` (jawaban UCI),
`compare` (dua langkah UCI), `play` (tujuan).

### Sumber pengetahuan

- Database pembukaan: [lichess-org/chess-openings](https://github.com/lichess-org/chess-openings) (CC0) — nama, ECO, langkah; dikenali per posisi sehingga transposisi tetap terdeteksi.
- Penjelasan keluarga pembukaan disusun dari artikel Wikipedia tiap pembukaan (tautan ada di setiap halaman) dan dicek dengan Stockfish.
- Semua jawaban pelajaran *find* diverifikasi otomatis sebagai langkah terbaik Stockfish (`cargo test`).

### Papan (semua tab)

- **Seret** buah atau klik-klik untuk melangkah.
- **Panah:** klik kanan + seret dari petak awal ke petak tujuan. Tanpa tombol = oranye, **Shift** = hijau, **Ctrl** = merah, **Alt** = biru. Ulangi panah yang sama untuk menghapusnya.
- **Klik kanan** satu petak = tandai petak. **Klik kiri** di papan = hapus semua anotasi.

### Pengguna (multi-user)

Pilih pengguna di kiri atas (👤). Setiap pengguna punya file database sendiri
(`coach.db`, `coach_<nama>.db`), jadi partai, statistik, dan drill kamu tidak tercampur dengan
orang lain yang memakai aplikasi yang sama.

### Kategori kesalahan (untuk statistik)

| Kategori | Sisi | Kapan dipakai |
|---|---|---|
| Membiarkan mat | Pertahanan | Setelah langkahmu lawan punya mat paksa |
| Buah menggantung | Pertahanan | Langkahmu membuat buah bisa dimakan dengan untung (SEE) |
| Gagal bertahan dari ancaman | Pertahanan | Ancaman lawan **sudah ada** sebelum langkahmu dan tidak ditangani |
| Mengizinkan taktik lawan | Pertahanan | Balasan lawan menciptakan serangan ganda/garpu |
| Keselamatan raja | Pertahanan | Perisai raja melemah dan lawan mendapat serangan skak |
| Melewatkan mat | Serangan | Ada mat paksa yang tidak kamu mainkan (label review: *Peluang terlewat*) |
| Melewatkan taktik/serangan | Serangan | Langkah terbaik memenangkan materi/forcing tapi terlewat |
| Teknik endgame | Strategi | Posisi memburuk di endgame tanpa taktik langsung |
| Posisional/strategi | Strategi | Posisi memburuk tanpa taktik langsung |

Klasifikasi memakai **penurunan peluang menang** (rumus Lichess): kurang tepat ≥ 5, kesalahan ≥ 10,
blunder ≥ 15 poin persen (bisa diubah di Pengaturan). Langkah bagus dibedakan lagi: *Brilian* =
langkah terbaik/hampir terbaik yang mengorbankan buah (dan posisi belum menang mutlak), *Langkah
hebat* = satu-satunya langkah bagus (alternatif kedua ≥ 20 poin lebih buruk, dari analisis MultiPV 2),
*Teori* = masih mengikuti jalur pembukaan di tab Teori, *Peluang terlewat* = kesalahan karena
melewatkan taktik/mat. Setiap kesalahan juga dicatat fase
(pembukaan/middlegame/endgame), situasi (unggul/seimbang/tertekan), buah yang digerakkan, dan
tekanan waktu (jika PGN berisi `[%clk]`).

## Build dari kode sumber

1. Install **Rust** dari <https://rustup.rs>. Di Windows, install juga **Visual Studio Build
   Tools** dengan workload *Desktop development with C++*.
2. Taruh engine di folder `engines\` (lihat [engines/README.md](../engines/README.md)), misalnya
   `engines\stockfish\stockfish-windows-x86-64-avx2.exe`.
3. Di folder proyek jalankan `build.bat` (atau `cargo build --release`). Build pertama ±3–6 menit.
4. Jalankan `target\release\chess-coach.exe` (atau `run.bat`). Engine di `engines\` terdeteksi
   otomatis; engine lain dipilih di **Pengaturan → Chess engine**.

Installer dan versi portable resmi dibuat otomatis oleh GitHub Actions
(`.github/workflows/build-windows.yml`): setiap push ke `main` menghasilkan artifact, dan setiap
tag `v*` (mis. `v5.2.0`) diterbitkan di halaman *Releases*. Untuk membuat installer di komputer
sendiri: pasang [NSIS](https://nsis.sourceforge.io) lalu jalankan `installer\buat-installer.bat`
setelah `build.bat`. Skrip ini membaca versi dari `Cargo.toml`, menolak bila `chess-coach.exe`
belum di-build ulang, dan hanya membundel `engines\stockfish` (Lc0, file zip, atau engine lain di
`engines\` tidak ikut — tambahkan lewat Pengaturan bila perlu).

## Aplikasi tidak mau terbuka

Chess Coach memakai OpenGL 2.0+ untuk menggambar jendela. Komputer tanpa driver grafis yang
memadai — paling sering **mesin virtual tanpa akselerasi 3D** — hanya punya OpenGL 1.1, sehingga
versi lama langsung tertutup tanpa pesan. Sejak v5.5.2:

1. Bila OpenGL gagal, aplikasi otomatis membuka ulang dirinya dengan **renderer cadangan**
   (wgpu: DirectX 12, termasuk adaptor perangkat lunak *Microsoft Basic Render Driver*/WARP).
   Pilihan ini diingat di `%APPDATA%\ChessCoach\renderer.txt`; hapus file itu untuk kembali ke OpenGL.
2. Bila kedua renderer gagal, muncul pesan galat. Rinciannya tercatat di
   `%APPDATA%\ChessCoach\startup-log.txt` (termasuk *panic* bila aplikasi tertutup mendadak).
3. Di VM: aktifkan *3D acceleration* (VirtualBox: Display → Enable 3D Acceleration, grafis
   VBoxSVGA; VMware: Accelerate 3D graphics), atau pasang Guest Additions/VMware Tools.
   Renderer perangkat lunak berjalan, tetapi lebih lambat.
4. Memaksa renderer: jalankan dengan variabel lingkungan `CHESS_COACH_RENDERER=wgpu` atau `glow`.

## Impor massal dari terminal

```
chess-coach.exe --analyze partai_lichess.pgn --profile Geen --user namakamu --depth 14
```

Semua partai di file dianalisis dan disimpan ke statistik pengguna `--profile` (dibuat bila belum
ada). Hanya langkah milik `--user` (username Lichess/Chess.com) yang dihitung.

## Data

Pengaturan dan database (`coach.db`, SQLite) tersimpan di `%APPDATA%\ChessCoach`. Lihat juga
[PRIVACY.md](../PRIVACY.md).

## Struktur kode

```
src/
  engine.rs       klien UCI (MultiPV, searchmoves, streaming), deteksi engine di folder engines/
  explorer.rs     explorer lokal "Partai saya" (statistik dari arsip sendiri)
  gpu.rs          deteksi GPU (semua brand/generasi) & saran engine
  features.rs     SEE, buah menggantung, ancaman, garpu, keselamatan raja, struktur pion, fase
  analysis.rs     parser PGN, peluang menang, klasifikasi, kategori kesalahan, review paralel
  coach.rs        pelatih bertahap: situasi, strategi, buah, jawaban; kenapa langkah salah; motif kesalahan
  movelist.rs     tabel langkah compact (1 baris = putih + hitam)
  explain.rs      Pelatih: alasan tiap langkah, penjelasan variasi, perbandingan A vs B, rencana struktur pion
  openings.rs     database pembukaan Lichess (assets/openings/*.tsv), deteksi per posisi
  content.rs      pengetahuan pembukaan & kursus (assets/content/*.json + folder pengguna)
  online.rs       impor Chess.com/Lichess/URL PGN, Lichess Opening Explorer
  commentary.rs   komentar otomatis posisi
  pieces.rs       gambar bidak vektor (cburnett) untuk papan aplikasi & dokumen
  render.rs       gambar papan, grafik, kartu ringkasan (PNG) untuk dokumen
  report.rs       isi dokumen review, penekanan teks, daftar isi; penulis Word (.docx) dan PDF (+ tautan/bookmark via lopdf)
  db.rs           SQLite: arsip partai, review, langkah, drill, statistik
  board.rs        widget papan catur (egui)
  theme.rs        warna & komponen UI (tombol hijau, tab, kartu, gelembung pelatih, bar pemain)
  app.rs          kerangka aplikasi, navigasi, layanan engine di thread terpisah, job review
  ui_play.rs      Main      ui_board.rs   Analisis/Review/Jelajah     ui_learn.rs  Belajar
  ui_archive.rs   Arsip     ui_progress.rs Progres & Rencana     ui_stats.rs   Statistik   ui_drill.rs  Latihan kesalahan   ui_settings.rs
  koleksi.rs      Koleksi variasi & titik latihan (SQLite), ujung variasi, indeks "Koleksiku"
  rapor.rs        perkiraan rating, penilaian per fase, simpulan; kurikulum (assets/content/curriculum.json)
  xp.rs           XP dari bukti belajar, streak, baris Bidu
  mascot.rs       karakter (SVG dari tools/mascots.py → mascot_data.rs) dirender ke tekstur
  ui_rapor.rs     Rapor   ui_jalur.rs  Belajar › Jalur   ui_jelajah.rs  Penjelajah pembukaan   ui_koleksi.rs  Arsip › Koleksi
```

`cargo test` menjalankan tes unit (SEE, garpu, PGN, database pembukaan, validitas konten & jawaban
pelajaran terhadap Stockfish, penjelasan, review paralel, parser sumber online).

Font papan: DejaVu Sans (lisensi bebas Bitstream Vera/DejaVu), di `assets/`.
