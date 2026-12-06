# Kebijakan Privasi

*Berlaku sejak 6 Desember 2026 · Chess Coach versi 5.2*

Chess Coach adalah aplikasi desktop yang berjalan sepenuhnya di komputermu. Pengembang
**tidak mengumpulkan, menerima, atau menyimpan** data apa pun dari penggunanya.

## Data yang disimpan di komputermu

Semua data ada di folder `%APPDATA%\ChessCoach` (Windows) atau `~/.local/share/ChessCoach`
(Linux) dan hanya bisa dibaca oleh akun komputermu:

| File | Isi |
|---|---|
| `settings.json` | Pengaturan aplikasi, nama profil, username Chess.com/Lichess yang kamu isi, **token Lichess** (jika diisi, disimpan sebagai teks biasa) |
| `coach.db`, `coach_<nama>.db` | Arsip partai (PGN), hasil review, statistik kesalahan, riwayat drill & pelajaran |

Hapus folder itu untuk menghapus seluruh data. Uninstaller menanyakan apakah data ini ikut dihapus.

## Koneksi internet

Chess Coach hanya terhubung ke internet ketika **kamu** memakai fitur berikut:

| Fitur | Server | Data yang dikirim |
|---|---|---|
| Impor partai Chess.com | `api.chess.com` | Username yang kamu ketik |
| Impor partai / tautan Lichess | `lichess.org` | Username atau ID partai |
| Impor dari URL `.pgn` | Alamat yang kamu masukkan | Permintaan unduh biasa |
| Jelajah: Master / Lichess / Pemain Lichess | `explorer.lichess.ovh` | Posisi papan (FEN), filter, nama pemain (jika dipilih), dan token Lichess-mu |
| Tautan "Dukung developer" / unduhan | Browser-mu | Sesuai situs yang kamu buka |

Tidak ada telemetri, analitik, iklan, atau pelacakan. Layanan di atas tunduk pada kebijakan
privasi masing-masing (Chess.com, Lichess).

## Dukungan lewat QRIS

Pembayaran QRIS diproses sepenuhnya oleh aplikasi bank/e-wallet yang kamu pakai. Chess Coach
tidak melihat maupun menyimpan data pembayaran.

## Kontak

Pertanyaan tentang privasi: buka *issue* di https://github.com/ahmadhdrtech/chess-coach/issues.
