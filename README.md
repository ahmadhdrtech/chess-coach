<p align="center">
  <img src="docs/images/thumbnail-1600x900.png" alt="Chess Coach — pelatih catur desktop bertenaga Stockfish" width="100%">
</p>

<p align="center">
  <a href="https://github.com/ahmadhdrtech/chess-coach/releases/latest"><b>⬇ Unduh untuk Windows</b></a> ·
  <a href="docs/PANDUAN.md">Panduan lengkap</a> ·
  <a href="docs/SPESIFIKASI.md">Spesifikasi</a> ·
  <a href="#dukung-pengembangan">Dukung developer</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="Lisensi GPL-3.0" src="https://img.shields.io/badge/lisensi-GPL--3.0-81b64c"></a>
  <img alt="Windows 10/11 64-bit" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(64--bit)-2f6fa8">
  <img alt="Rust" src="https://img.shields.io/badge/dibuat%20dengan-Rust-b7410e">
  <a href="https://github.com/ahmadhdrtech/chess-coach/actions/workflows/build-windows.yml"><img alt="Build" src="https://github.com/ahmadhdrtech/chess-coach/actions/workflows/build-windows.yml/badge.svg"></a>
</p>

# <img src="assets/icon/icon256.png" alt="" width="44" align="top"> Chess Coach

**Chess Coach** adalah aplikasi catur desktop gratis dan open source untuk berlatih melawan
Stockfish, me-review partai seperti di chess.com, dan—yang terpenting—**memahami kenapa** sebuah
langkah salah. Setiap kesalahanmu dikelompokkan secara statistik, lalu dijadikan latihan terarah,
sehingga kamu tahu persis apa yang perlu diperbaiki.

Fokusnya bukan menghafal variasi, tetapi melatih kepekaan: melihat ancaman, menemukan peluang,
menghitung lebih cepat dan tepat, lalu memilih strategi.

## Daftar isi

1. [Fitur utama](#fitur-utama)
2. [Unduh & pasang](#unduh--pasang)
3. [Mulai cepat](#mulai-cepat)
4. [Engine lain](#engine-lain) — termasuk [Punya GPU?](#punya-gpu)
5. [Spesifikasi singkat](#spesifikasi-singkat)
6. [Build dari kode sumber](#build-dari-kode-sumber)
7. [Dukung pengembangan](#dukung-pengembangan)
8. [Lisensi & legal](#lisensi--legal)

## Fitur utama

| | |
|---|---|
| **Game Review ala chess.com** — akurasi, klasifikasi Brilian/Hebat/Terbaik … Blunder/Peluang terlewat, grafik peluang menang, momen penting. Standar penilaian Chess.com (termasuk penyesuaian rating), Lichess, atau kustom. | <img src="docs/screenshots/01-review-momen.png" width="420"> |
| **"Kenapa salah?" di papan** — balasan lawan digambar dengan panah bernomor, plus penjelasan dalam bahasa manusia: penjaga yang pergi, buah tak terjaga, ancaman yang terlewat, akibat materinya. | <img src="docs/screenshots/03-kenapa-salah.png" width="420"> |
| **Pelatih langkah demi langkah** — jelaskan langkah terbaik atau bandingkan dua langkah ±5 langkah ke depan. Klik langkah mana pun untuk memainkannya di papan, lanjutkan dengan ◀ ▶, lalu **Esc** untuk kembali. | <img src="docs/screenshots/04-variasi-di-papan.png" width="420"> |
| **Main melawan Stockfish** — level 0–20, jam catur, premove, takeback, komentar posisi (ancaman, peluang, strategi) dan petunjuk bertahap yang tidak langsung membocorkan jawaban. Mulai dari posisi awal, pembukaan pilihan, atau titik latihan; lawan memilih pembukaan bervariasi sehingga tiap partai berbeda. | <img src="docs/screenshots/05-main-vs-stockfish.png" width="420"> |
| **Latihan kesalahanku** — posisi dari kesalahanmu sendiri muncul lagi (jadwal berulang). Petunjuk bertahap: situasi → strategi → buah → jawaban. | <img src="docs/screenshots/06-latihan-kesalahan.png" width="420"> |
| **Rapor & arah belajar (v5.5)** — perkiraan rating dari partai yang direview (dengan rentang ketidakpastian), penilaian per fase (pembukaan, taktik, strategi, endgame, keselamatan raja) terhadap kurikulum di rentang ratingmu, simpulan, dan statistik pembukaanmu. Statistik kesalahan (9 kategori, 14 motif) dan rencana belajar ada di tab yang sama. | <img src="docs/screenshots/15-rapor.png" width="420"> |
| **Jalur belajar (v5.5)** — unit Pembukaan, Taktik, Strategi, Endgame sesuai rentang rating; antrian perbaikan (kesalahan lama, titik latihan, partai belum direview); duel melawan Bayang. XP hanya dari bukti belajar — main tanpa review tidak memberi XP. | <img src="docs/screenshots/16-jalur.png" width="420"> |
| **Penjelajah pembukaan (v5.5)** — gaya lichess.org/opening: posisi & langkah dulu, nama muncul setelah posisinya tercapai. Ulangi baris, main dari posisi itu, atau simpan sebagai titik latihan. | <img src="docs/screenshots/17-penjelajah-pembukaan.png" width="420"> |
| **Koleksi variasi & ujung variasi (v5.5)** — simpan baris engine (☆) beserta evaluasi & kedalamannya, lihat posisi di ujung variasi beserta penjelasannya, telusuri koleksi seperti Jelajah, beri catatan, dan mainkan dari titik latihan di halaman Main. | <img src="docs/screenshots/20-ujung-variasi.png" width="420"> |
| **Belajar pembukaan** — 3.800+ variasi bernama (offline), 30 keluarga pembukaan dengan ide, rencana, jebakan, dan kuis hafalan; 4 kursus middlegame & endgame (21 pelajaran: rokade, struktur pion, garpu, skak ganda, mat baris belakang, file terbuka, Lucena, Philidor, terobosan pion, Ratu vs pion, mat dua Gajah, aturan remis) — jawabannya diverifikasi Stockfish. | <img src="docs/screenshots/07-belajar-pembukaan.png" width="420"> |
| **Jelajah** — statistik langkah dari database Master, Lichess, Pemain Lichess, atau **partaimu sendiri** (offline); dimuat otomatis setiap langkah berganti. | <img src="docs/screenshots/08-jelajah.png" width="420"> |
| **Ekspor review ke PDF & Word** — dokumen tersusun rapi: sampul berisi info partai, kata pengantar, daftar isi bertautan, setiap bab di halaman baru, diagram setiap langkah, ucapan terima kasih, dan halaman tentang aplikasi. Huruf Poppins. | <img src="docs/screenshots/14-ekspor-pdf.png" width="420"> |

Fitur lain: arsip partai dengan impor dari **Chess.com / Lichess / PGN**, review massal di latar
belakang, multi-pengguna (data terpisah), **engine UCI lain** selain Stockfish, **tema gelap & terang**, aturan remis yang bisa diatur (pengulangan 3/5 kali, 50/75 langkah, materi tidak cukup),
tampilan satu layar tanpa gulir mulai 1280 × 720, papan hijau ala chess.com atau cokelat, semuanya
dalam Bahasa Indonesia.

<details>
<summary><b>Lihat semua screenshot</b></summary>

| | |
|---|---|
| <img src="docs/screenshots/02-review-ringkasan.png" alt="Ringkasan review"> | <img src="docs/screenshots/09-progres.png" alt="Progres & rencana belajar"> |
| Ringkasan review & tabel langkah | Progres & rencana belajar |
| <img src="docs/screenshots/11-arsip.png" alt="Arsip partai"> | <img src="docs/screenshots/12-pengaturan-engine.png" alt="Pengaturan engine"> |
| Arsip partai & impor | Pengaturan: engine, standar penilaian |
| <img src="docs/screenshots/13-dukung-developer.png" alt="Dukung developer"> | <img src="docs/screenshots/08-jelajah.png" alt="Jelajah"> |
| Dukung developer (QRIS) | Jelajah: statistik pembukaan |
| <img src="docs/screenshots/18-pelajaran-interaktif.png" alt="Pelajaran interaktif"> | <img src="docs/screenshots/19-koleksi.png" alt="Koleksi variasi"> |
| Pelajaran: notasi di teks menyorot papan | Arsip › Koleksi variasi |
| <img src="docs/screenshots/21-main-mulai-dari.png" alt="Main: mulai dari pembukaan"> | <img src="docs/screenshots/10-statistik.png" alt="Statistik kesalahan"> |
| Main: mulai dari pembukaan / titik latihan | Rapor › Kesalahan |

</details>

## Unduh & pasang

1. Buka halaman **[Releases](https://github.com/ahmadhdrtech/chess-coach/releases/latest)**.
2. Unduh **`ChessCoach-Setup-x.y.z.exe`** lalu jalankan. Tidak perlu hak administrator, Rust,
   maupun Visual C++ Runtime. Stockfish sudah termasuk.
   *Atau* unduh versi **portable `.zip`**, ekstrak, lalu jalankan `chess-coach.exe`.
3. Windows SmartScreen mungkin memperingatkan karena installer belum ditandatangani:
   klik **More info → Run anyway**.

Update cukup dengan memasang versi baru — partai, review, dan progresmu tetap aman di
`%APPDATA%\ChessCoach`.

**Tidak mau terbuka (mis. di mesin virtual)?** Sejak v5.5.2 Chess Coach otomatis pindah ke renderer
cadangan (DirectX 12/WARP) bila OpenGL 2.0 tidak tersedia. Bila tetap gagal, muncul pesan galat dan
catatannya ada di `%APPDATA%\ChessCoach\startup-log.txt`. Di VirtualBox/VMware, aktifkan
*3D acceleration* pada pengaturan display VM.

## Mulai cepat

1. **Pengaturan → Pengguna**: isi username Chess.com/Lichess-mu agar warnamu dikenali saat impor.
2. **Arsip → Impor partai**: ketik `chess.com NAMAMU` atau `lichess NAMAMU`, lalu **Unduh ke Arsip**.
3. **★ Review semua yang belum** — review berjalan di latar belakang dengan beberapa engine paralel.
4. Buka partai → tab **Review**: telusuri momen penting, tekan **Kenapa salah?**, **Cari sendiri**,
   atau **📄 Ekspor PDF**.
5. **Statistik** dan **Progres** menunjukkan kelemahan utamamu; **Belajar → Latihan kesalahanku**
   melatihnya.

Penjelasan setiap fitur ada di **[docs/PANDUAN.md](docs/PANDUAN.md)**.

## Engine lain

Taruh engine UCI apa pun di folder `engines\` di samping aplikasi, lalu pilih di
**Pengaturan → Chess engine** (atau **+ Tambah engine…**). Engine open source populer:

| Engine | Ciri khas |
|---|---|
| [Stockfish](https://stockfishchess.org/download/) | Terkuat di dunia, bawaan Chess Coach |
| [Leela Chess Zero (Lc0)](https://lczero.org/play/quickstart/) | Jaringan saraf ala AlphaZero, paling cepat dengan GPU |
| [Maia](https://github.com/CSSLab/maia-chess) | Jaringan Lc0 yang meniru gaya manusia 1100–1900 — lawan latihan yang "manusiawi" |
| [Berserk](https://github.com/jhonnold/berserk) | Sangat kuat, gaya agresif |
| [Ethereal](https://github.com/AndyGrant/Ethereal) | Kuat, kode rapi |
| [Koivisto](https://github.com/Luecx/Koivisto) · [Stormphrax](https://github.com/Ciekce/Stormphrax) · [Obsidian](https://github.com/gab8192/Obsidian) | Engine NNUE papan atas |
| [Caissa](https://github.com/Witek902/Caissa) · [Alexandria](https://github.com/PGG106/Alexandria) · [Viridithas](https://github.com/cosmobobak/viridithas) (Rust) | Kuat & aktif dikembangkan |
| [Patricia](https://github.com/Adam-Kulju/Patricia) | Sangat agresif — seru untuk latihan bertahan |

Petunjuk lengkap: [engines/README.md](engines/README.md).

### Punya GPU?

**Pengaturan → Kartu grafis** mendeteksi semua GPU (NVIDIA, AMD/ATI, Intel, dll., generasi lama
maupun baru) dan memberi saran: misalnya RTX/RX 6000+/Arc → pakai **Lc0/Maia** build GPU yang jauh
lebih cepat, GPU terintegrasi → tetap Stockfish. Stockfish sendiri hanya memakai CPU. Di laptop
dual-GPU, Chess Coach otomatis meminta GPU diskret (NVIDIA Optimus / AMD PowerXpress).

## Spesifikasi singkat

| | Minimum | Disarankan |
|---|---|---|
| OS | Windows 10 64-bit | Windows 11 64-bit |
| CPU | x86-64, 2 core | 4+ core dengan AVX2 |
| RAM | 4 GB | 8 GB |
| Penyimpanan | 250 MB | 1 GB (arsip besar + ekspor) |
| Layar | 1280 × 800 | 1600 × 900 |

Terpasang ±100–135 MB; data ±80 KB per partai yang direview. Rincian lengkap (pemakaian RAM,
kecepatan review, ukuran dokumen ekspor): **[docs/SPESIFIKASI.md](docs/SPESIFIKASI.md)**.

## Build dari kode sumber

```bash
git clone https://github.com/ahmadhdrtech/chess-coach.git
cd chess-coach
# taruh Stockfish di engines/stockfish/ (lihat engines/README.md)
cargo build --release
./target/release/chess-coach        # Windows: target\release\chess-coach.exe
```

Butuh Rust stabil (<https://rustup.rs>); di Windows juga Visual Studio Build Tools (C++). Installer
dan versi portable dibuat otomatis oleh GitHub Actions untuk setiap rilis.

Membuat installer sendiri di Windows: jalankan `build.bat`, lalu `installer\buat-installer.bat`
(butuh [NSIS](https://nsis.sourceforge.io)). Versi dibaca dari `Cargo.toml` dan hanya Stockfish
(`engines\stockfish`) yang dibundel — engine lain di folder `engines\` tidak ikut.

## Dukung pengembangan

Chess Coach gratis untuk semua orang. Kalau aplikasi ini membantu latihanmu, kamu bisa mendukung
pengembangannya lewat **QRIS** (semua bank & e-wallet). Nominal bebas, sepenuhnya sukarela — tombol
**☕ Dukung developer** juga ada di dalam aplikasi.

<p align="center"><img src="docs/images/qris.png" alt="QRIS AhmadHdr Solutions — NMID ID1026498810690" width="300"></p>

Cara lain: beri ⭐ di repositori ini, laporkan bug, atau sarankan fitur di
[Issues](https://github.com/ahmadhdrtech/chess-coach/issues).

## Lisensi & legal

Chess Coach © 2026 AhmadHdr Solutions — perangkat lunak bebas di bawah
**[GNU GPL v3.0 atau lebih baru](LICENSE)**.

* [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) — Stockfish (GPL-3.0), gambar bidak cburnett
  (GPL-2.0+), database pembukaan Lichess (CC0), font DejaVu, dan pustaka Rust.
* [PRIVACY.md](PRIVACY.md) — semua data tersimpan di komputermu; tanpa telemetri.
* [DISCLAIMER.md](DISCLAIMER.md) — tanpa jaminan; jangan pakai engine saat partai berlangsung (fair play).
* [CONTRIBUTING.md](CONTRIBUTING.md) — cara berkontribusi.

Chess Coach tidak berafiliasi dengan Chess.com, Lichess, maupun proyek Stockfish.
