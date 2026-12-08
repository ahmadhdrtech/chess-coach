@echo off
REM Membuat installer Chess Coach di komputer sendiri (versi resmi dibuat otomatis oleh GitHub Actions).
REM Butuh NSIS (https://nsis.sourceforge.io). Jalankan dari folder chess-coach\installer setelah build.bat.
REM Versi diambil dari Cargo.toml; hanya engine Stockfish yang dibundel (sama seperti rilis resmi).
REM Engine lain (mis. Lc0) di folder engines\ TIDAK ikut - tambahkan lewat Pengaturan > Engine.
setlocal
cd /d "%~dp0"
set NSIS="%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist %NSIS% set NSIS="%ProgramFiles%\NSIS\makensis.exe"
if not exist %NSIS% (
  echo NSIS belum terpasang. Unduh dari https://nsis.sourceforge.io lalu jalankan lagi.
  pause
  exit /b 1
)
set VER=
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version" ..\Cargo.toml') do if not defined VER set VER=%%~v
if not defined VER (echo Versi tidak terbaca dari Cargo.toml & pause & exit /b 1)
if not exist ..\target\release\chess-coach.exe (echo Build dulu dengan build.bat & pause & exit /b 1)
findstr /m /c:"%VER%" ..\target\release\chess-coach.exe >nul
if errorlevel 1 (
  echo chess-coach.exe di target\release belum versi %VER% - jalankan build.bat dulu.
  pause
  exit /b 1
)
if not exist ..\engines\stockfish (echo Taruh Stockfish di folder engines\stockfish dulu. & pause & exit /b 1)
echo Membuat installer Chess Coach %VER% ...
copy /Y ..\target\release\chess-coach.exe . >nul
copy /Y ..\LICENSE LICENSE.txt >nul
copy /Y ..\THIRD-PARTY-NOTICES.md THIRD-PARTY-NOTICES.txt >nul
if exist engines rmdir /S /Q engines
xcopy /E /I /Q ..\engines\stockfish engines\stockfish >nul
%NSIS% /DVERSION=%VER% chess-coach.nsi
if errorlevel 1 (echo Gagal membuat installer. & pause & exit /b 1)
del chess-coach.exe LICENSE.txt THIRD-PARTY-NOTICES.txt
rmdir /S /Q engines
echo.
echo Selesai: installer\ChessCoach-Setup-%VER%.exe
pause
