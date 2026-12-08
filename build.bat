@echo off
REM Build Chess Coach (release). Butuh Rust: https://rustup.rs
cd /d "%~dp0"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust belum terinstall. Unduh rustup-init.exe dari https://rustup.rs lalu jalankan lagi.
  pause
  exit /b 1
)
set VER=
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version" Cargo.toml') do if not defined VER set VER=%%~v
echo Membangun Chess Coach %VER% ...
cargo build --release
if errorlevel 1 (
  echo Build gagal.
  pause
  exit /b 1
)
echo.
echo Selesai: target\release\chess-coach.exe (versi %VER%)
echo Untuk installer: jalankan installer\buat-installer.bat
pause
