@echo off
REM Membuat installer Chess Coach di komputer sendiri (versi resmi dibuat otomatis oleh GitHub Actions).
REM Butuh NSIS (https://nsis.sourceforge.io). Jalankan dari folder chess-coach\installer setelah build.bat.
setlocal
set NSIS="%ProgramFiles(x86)%\NSIS\makensis.exe"
if not exist %NSIS% set NSIS="%ProgramFiles%\NSIS\makensis.exe"
if not exist %NSIS% (
  echo NSIS belum terpasang. Unduh dari https://nsis.sourceforge.io lalu jalankan lagi.
  pause
  exit /b 1
)
if not exist ..\target\release\chess-coach.exe (echo Build dulu dengan build.bat & pause & exit /b 1)
if not exist ..\engines\stockfish (echo Taruh Stockfish di folder engines\stockfish dulu. & pause & exit /b 1)
copy /Y ..\target\release\chess-coach.exe . >nul
copy /Y ..\LICENSE LICENSE.txt >nul
copy /Y ..\THIRD-PARTY-NOTICES.md THIRD-PARTY-NOTICES.txt >nul
if exist engines rmdir /S /Q engines
xcopy /E /I /Q ..\engines engines >nul
del engines\README.md 2>nul
%NSIS% chess-coach.nsi
if errorlevel 1 (echo Gagal membuat installer. & pause & exit /b 1)
del chess-coach.exe LICENSE.txt THIRD-PARTY-NOTICES.txt
rmdir /S /Q engines
echo.
echo Selesai: installer\ChessCoach-Setup-*.exe
pause
