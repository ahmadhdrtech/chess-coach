# Pemberitahuan Pihak Ketiga (Third-Party Notices)

Chess Coach © 2026 AhmadHdr Solutions, dirilis di bawah **GNU General Public License v3.0 atau
lebih baru** (lihat `LICENSE`). Chess Coach memakai karya-karya berikut. Semua lisensinya
kompatibel dengan GPL-3.0. Hak cipta tetap milik masing-masing pemegangnya.

## Engine catur

| Komponen | Lisensi | Sumber |
|---|---|---|
| **Stockfish** (disertakan di installer, folder `engines/stockfish/`) | GPL-3.0 | https://github.com/official-stockfish/Stockfish |

Stockfish adalah program terpisah yang dijalankan Chess Coach lewat protokol UCI. Teks lisensi
(`Copying.txt`) dan daftar pengembang (`AUTHORS`) ikut terpasang di `engines/stockfish/`.
Kode sumber lengkap untuk versi yang disertakan tersedia di halaman rilis resmi Stockfish
(https://github.com/official-stockfish/Stockfish/releases). Engine lain yang ditambahkan
pengguna tunduk pada lisensinya masing-masing.

## Aset

| Aset | Pembuat | Lisensi | Sumber |
|---|---|---|---|
| Gambar bidak "cburnett" (`assets/pieces/`) | Colin M.L. Burnett | GPL-2.0-or-later | https://github.com/lichess-org/lila (public/piece/cburnett) |
| Database nama pembukaan (`assets/openings/`) | Kontributor lichess-org/chess-openings | CC0-1.0 | https://github.com/lichess-org/chess-openings |
| Font DejaVu Sans & DejaVu Sans Bold (`assets/`) | DejaVu fonts team, berbasis Bitstream Vera | Bitstream Vera License + domain publik | https://dejavu-fonts.github.io |
| Font Poppins (`assets/fonts/Poppins-*.ttf`) — judul di aplikasi & dokumen ekspor | The Poppins Project Authors (Indian Type Foundry) | SIL Open Font License 1.1 (`assets/fonts/OFL-Poppins.txt`) | https://github.com/itfoundry/Poppins |
| Font Inter (`assets/fonts/Inter-*.otf`) — teks isi di aplikasi | The Inter Project Authors (Rasmus Andersson) | SIL Open Font License 1.1 (`assets/fonts/OFL-Inter.txt`) | https://github.com/rsms/inter |
| Font "Chess Coach Sans" (`assets/fonts/ChessCoachSans-*.ttf`) — teks dokumen PDF | Turunan Poppins + simbol (panah, centang, bintang) dari DejaVu Sans, dibuat dengan `tools/build_fonts.py`; diganti nama sesuai OFL | SIL Open Font License 1.1 + Bitstream Vera License | — |

## Pustaka Rust (crate) utama

| Crate | Lisensi |
|---|---|
| shakmaty, pgn-reader | GPL-3.0-or-later |
| eframe, egui, egui_plot | MIT OR Apache-2.0 |
| rusqlite, libsqlite3-sys (SQLite: domain publik) | MIT |
| serde, serde_json, ureq, dirs | MIT OR Apache-2.0 |
| rfd | MIT |
| docx-rs | MIT |
| genpdf | Apache-2.0 OR MIT |
| printpdf, lopdf | MIT |
| image | MIT / MIT OR Apache-2.0 |
| resvg | Apache-2.0 OR MIT |
| tiny-skia | BSD-3-Clause |
| ab_glyph | Apache-2.0 |

Daftar lengkap semua dependensi beserta versinya ada di `Cargo.lock`. Untuk membuat laporan
lisensi lengkap: `cargo install cargo-about && cargo about generate about.hbs`.

## Layanan pihak ketiga (opsional, butuh internet)

* **Chess.com Published-Data API** — impor partai publik berdasarkan username.
* **Lichess API & Opening Explorer** — impor partai dan statistik pembukaan (butuh token
  Lichess pribadi untuk explorer).

Chess Coach **tidak berafiliasi** dengan Chess.com, Lichess, maupun proyek Stockfish. Nama dan
merek dagang tersebut milik pemiliknya masing-masing dan disebut hanya untuk keperluan
identifikasi.
