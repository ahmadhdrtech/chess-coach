@echo off
REM Build Chess Coach (release). Butuh Rust: https://rustup.rs
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust belum terinstall. Unduh rustup-init.exe dari https://rustup.rs lalu jalankan lagi.
  pause
  exit /b 1
)
cargo build --release
if errorlevel 1 (
  echo Build gagal.
  pause
  exit /b 1
)
echo.
echo Selesai: target\release\chess-coach.exe
pause
