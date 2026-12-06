# Spesifikasi & Kebutuhan Sistem

Chess Coach 5.2 · aplikasi desktop native (Rust + egui), engine bawaan Stockfish.

## Kebutuhan sistem

| | Minimum | Disarankan |
|---|---|---|
| **Sistem operasi** | Windows 10 64-bit | Windows 11 64-bit |
| **Prosesor** | x86-64, 2 core | 4 core atau lebih (review berjalan paralel per core) |
| **Instruksi CPU** | x86-64 (lihat catatan Stockfish di bawah) | AVX2 (Intel Haswell 2013+ / AMD Ryzen) — Stockfish jauh lebih cepat |
| **RAM** | 4 GB | 8 GB atau lebih |
| **Grafis** | Driver dengan OpenGL 2.0 (hampir semua GPU/iGPU sejak ±2010) | Driver GPU terbaru; GPU diskret hanya perlu untuk engine jaringan saraf (Lc0/Maia) |
| **Layar** | 1280 × 800 | 1600 × 900 atau lebih |
| **Penyimpanan** | 250 MB kosong | 1 GB kosong (arsip ribuan partai + dokumen ekspor) |
| **Internet** | Tidak wajib | Untuk impor partai Chess.com/Lichess dan statistik Jelajah online |

Tidak perlu memasang Rust, Visual C++ Runtime, .NET, maupun Java. Installer tidak butuh hak
administrator (dipasang per pengguna di `%LOCALAPPDATA%\Programs\ChessCoach`).

> **Catatan Stockfish:** installer menyertakan build Stockfish *universal* bila rilis resminya
> tersedia (memilih instruksi CPU terbaik secara otomatis); bila tidak, build **AVX2**. Di CPU
> tanpa AVX2 (umumnya PC sebelum 2013), unduh build `x86-64` dari stockfishchess.org, taruh di
> folder `engines\`, lalu pilih di **Pengaturan → Chess engine**.

> Linux: Chess Coach bisa dibangun dari kode sumber (`cargo build --release`) dan dipakai dengan
> Stockfish dari paket distro. Build Linux belum didistribusikan resmi.

## Kebutuhan penyimpanan

### Aplikasi

| Komponen | Ukuran |
|---|---|
| Installer `ChessCoach-Setup-x.y.z.exe` | ±60–85 MB (tergantung build Stockfish) |
| Versi portable `.zip` | ±60–85 MB |
| `chess-coach.exe` | ±20–30 MB (sudah berisi database pembukaan, kursus, gambar bidak, dan font) |
| Stockfish (`engines\stockfish\`) | ±75–105 MB (sudah berisi jaringan saraf NNUE) |
| **Total terpasang** | **±100–135 MB** |

### Data pengguna (`%APPDATA%\ChessCoach`)

| Data | Perkiraan ukuran |
|---|---|
| Pengaturan (`settings.json`) | < 10 KB |
| Partai di arsip, belum direview | ±1–2 KB per partai |
| Partai yang sudah direview (evaluasi, variasi engine, klasifikasi, kategori) | ±80 KB per partai |
| Statistik drill, pelajaran, kuis | < 1 MB total |
| **Contoh:** 100 partai direview | ±8 MB |
| **Contoh:** 1.000 partai direview | ±80 MB |

Setiap profil pengguna punya database sendiri (`coach.db`, `coach_<nama>.db`).

### Dokumen ekspor (disimpan di lokasi pilihanmu)

| Jenis | Partai ±57 langkah, diagram setiap langkah | Tanpa diagram setiap langkah |
|---|---|---|
| PDF | ±6 MB, ±27 halaman | ±2 MB |
| Word (.docx) | ±9 MB | ±3 MB |

## Pemakaian sumber daya saat berjalan

Diukur pada PC 2 core, hash engine 128 MB:

| Proses | RAM | CPU |
|---|---|---|
| Chess Coach (antarmuka) | ±150 MB | rendah saat diam |
| Stockfish untuk analisis/lawan main (1 proses) | ±300 MB (hash 128 MB + NNUE) | penuh saat berpikir |
| Game Review paralel | + ±300 MB per engine tambahan | semua core yang dipakai |

Contoh: review dengan 3 engine paralel di PC 4 core ≈ 150 + 4 × 300 = ±1,35 GB RAM. Ubah jumlah
engine paralel dan ukuran hash di **Pengaturan** bila RAM terbatas.

**Kecepatan Game Review** (partai ±57 langkah = ±115 posisi):

| Preset | Batas per posisi | 2 core (1 engine review) | 8 core (7 engine review) |
|---|---|---|---|
| Cepat | kedalaman 12 / 0,25 dtk | ±22 dtk (terukur) | ±5 dtk |
| Standar | kedalaman 16 / 0,8 dtk | ±1,5–2,5 mnt | ±15–30 dtk |
| Mendalam | kedalaman 20 / 3 dtk | ±5–7 mnt | ±1–1,5 mnt |

Selain "Cepat 2 core", angka di atas dihitung dari batas waktu per posisi, belum diukur langsung;
hasil nyata bergantung pada CPU, kerumitan posisi, dan engine yang dipakai. Posisi kritis
diverifikasi ulang lebih dalam (maks. 16 posisi per partai).

## GPU

Stockfish (dan engine alpha-beta lain) **hanya memakai CPU** — GPU tidak mempercepatnya. GPU
berguna untuk tampilan aplikasi (OpenGL) dan untuk engine jaringan saraf **Lc0/Maia**.
**Pengaturan → Kartu grafis** mendeteksi GPU dan memberi saran:

| GPU terdeteksi | Contoh | Saran |
|---|---|---|
| Diskret modern | NVIDIA RTX 20–50, AMD RX 6000+, Intel Arc | Lc0/Maia build GPU (NVIDIA: CUDA/cuDNN; AMD/Intel: DirectX 12/ONNX-DirectML) — sangat cepat |
| Diskret | GTX 900–1600, RX 400–5000, Vega | Lc0/Maia build GPU, jaringan ukuran sedang |
| Diskret generasi lama | GTX 400–700, GT, Radeon HD | Lc0 build OpenCL dengan jaringan kecil, atau Stockfish |
| Terintegrasi | Intel HD/UHD/Iris Xe, AMD Radeon Graphics, NVIDIA MX | Stockfish (CPU) |
| Virtual / tanpa driver | Microsoft Basic Display, VM | Pasang driver GPU resmi |

Deteksi memakai WMI + registry di Windows (semua brand: NVIDIA, AMD/ATI, Intel, Qualcomm, Moore
Threads, Matrox, VIA/S3, adapter virtual) dan `lspci`/`/sys/class/drm` di Linux, ditambah GPU yang
dipakai OpenGL. Di laptop dual-GPU, exe mengekspor penanda NVIDIA Optimus & AMD PowerXpress agar
driver memakai GPU diskret.

## Spesifikasi teknis

| | |
|---|---|
| Bahasa & UI | Rust 2021, eframe/egui 0.31 (OpenGL via glow) |
| Aturan catur & PGN | shakmaty 0.27, pgn-reader 0.26 |
| Engine | Protokol UCI; Stockfish bawaan, engine UCI lain bisa ditambahkan (folder `engines\`) |
| Penyimpanan | SQLite (rusqlite, bundled) |
| Klasifikasi langkah | Standar Chess.com (ambang 5/10/20, Blunder wajib rugi konkret, penyesuaian rating), Lichess, atau kustom |
| Akurasi | Rumus Lichess (rata-rata tertimbang volatilitas + harmonik) |
| Database pembukaan | lichess-org/chess-openings (3.800+ variasi bernama, offline) |
| Statistik pembukaan | Lichess Masters / Lichess / Pemain Lichess (online, token gratis), Partai saya (offline) |
| Ekspor | PDF (genpdf + daftar isi bertautan & bookmark), Word (docx-rs) |
| Impor | File/teks PGN, Chess.com Published-Data API, Lichess API, URL `.pgn` |
| Bahasa antarmuka | Bahasa Indonesia |
| Lisensi | GNU GPL v3.0 atau lebih baru |
