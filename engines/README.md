# Folder engines

Chess Coach mencari engine catur (UCI) di folder ini — sampai dua tingkat subfolder.
Engine yang ditemukan bisa dipilih di **Pengaturan → Chess engine**.

```
engines/
├─ stockfish/
│  ├─ stockfish-windows-x86-64-avx2.exe   ← engine bawaan
│  ├─ Copying.txt                         ← lisensi GPL-3.0 Stockfish
│  └─ AUTHORS
└─ berserk/
   └─ berserk-13-x64.exe                  ← contoh engine tambahan
```

* **Stockfish**: unduh dari <https://stockfishchess.org/download/> (Windows: pilih versi
  `avx2`; untuk PC lama pilih `x86-64`). Installer resmi Chess Coach sudah menyertakannya.
* **Engine lain**: engine apa pun yang memakai protokol UCI. Yang sudah diuji dengan Chess Coach
  baru Stockfish; engine lain diuji otomatis saat ditambahkan (tombol **+ Tambah engine…** menolak
  file yang bukan engine UCI). Fitur penjelasan memakai opsi UCI `MultiPV` dan `searchmoves`;
  engine tanpa opsi itu tetap bisa dipakai untuk bermain.

## Engine open source populer

Daftar yang sama ada di aplikasi: **Pengaturan → Chess engine → Unduh engine open source populer**.
Unduh versi Windows dari bagian *Releases* tiap repositori, ekstrak ke subfolder di sini, lalu klik
**Cari di folder engines**.

| Engine | Ciri khas | Tautan |
|---|---|---|
| Stockfish | Terkuat di dunia, bawaan Chess Coach (GPL-3.0) | https://stockfishchess.org/download/ |
| Leela Chess Zero (Lc0) | Jaringan saraf ala AlphaZero; paling cepat dengan GPU, butuh file jaringan di folder yang sama (GPL-3.0) | https://lczero.org/play/quickstart/ |
| Maia | Jaringan Lc0 yang meniru gaya manusia rating 1100–1900 — cocok untuk latihan | https://github.com/CSSLab/maia-chess |
| Berserk | Sangat kuat, gaya agresif (GPL-3.0) | https://github.com/jhonnold/berserk |
| Ethereal | Kuat, kode rapi & terkenal di komunitas (GPL-3.0) | https://github.com/AndyGrant/Ethereal |
| Koivisto | Kuat, NNUE sendiri | https://github.com/Luecx/Koivisto |
| Stormphrax | NNUE dilatih dari nol | https://github.com/Ciekce/Stormphrax |
| Obsidian | Salah satu engine open source terkuat | https://github.com/gab8192/Obsidian |
| Caissa | Kuat, gaya bermain menarik | https://github.com/Witek902/Caissa |
| Viridithas | Ditulis dengan Rust | https://github.com/cosmobobak/viridithas |
| Alexandria | Kuat, NNUE | https://github.com/PGG106/Alexandria |
| Patricia | Dirancang sangat agresif — seru untuk latihan menyerang/bertahan | https://github.com/Adam-Kulju/Patricia |

Lisensi tiap engine bisa berbeda — cek file `LICENSE`/`COPYING` di repositorinya. Saat menyebarkan
ulang engine (mis. dalam paket sendiri), patuhi lisensinya.

File engine **tidak** ikut ke repositori Git (terlalu besar); hanya README ini yang di-commit.

## Catatan Lc0 / Maia

- Lc0 butuh **file jaringan** (mis. `*.pb.gz`) di folder yang sama dengan `lc0.exe`. Tanpa itu Lc0
  bisa dijalankan tetapi gagal menganalisis — Chess Coach menampilkan pesan galatnya di
  Pengaturan → Engine. Jaringan yang disarankan: https://lczero.org/play/networks/bestnets/
- Pilih build yang cocok: NVIDIA → `cuda`/`cudnn`, AMD/Intel → `onnx-dml`, tanpa GPU → `cpu`
  (lambat; analisis dibatasi waktu agar aplikasi tetap responsif).
- Lc0 tidak punya pengaturan *Skill Level*; di tab Main kekuatannya dibatasi lewat jumlah node.
- Kalau engine macet atau berhenti, Chess Coach menghentikan pencarian, memulai ulang engine, dan
  kamu bisa langsung beralih ke engine lain tanpa menutup aplikasi.

