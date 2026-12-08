; Installer Chess Coach (NSIS 3, Modern UI 2)
; Dipasang per pengguna (tanpa hak admin) ke %LOCALAPPDATA%\Programs\ChessCoach.
; Data (partai, review, drill, progres) tetap di %APPDATA%\ChessCoach dan TIDAK
; dihapus saat update; saat uninstall pengguna ditanya mau dihapus atau tidak.

Unicode true
SetCompressor /SOLID lzma

!define APPNAME     "Chess Coach"
!define APPID       "ChessCoach"
!ifndef VERSION
  !error "VERSION belum diisi. Jalankan lewat buat-installer.bat (membaca Cargo.toml) atau makensis /DVERSION=x.y.z"
!endif
!define PUBLISHER   "AhmadHdr Solutions"
!define UNINSTKEY   "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPID}"

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"

Name "${APPNAME}"
OutFile "ChessCoach-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\${APPID}"
InstallDirRegKey HKCU "Software\${APPID}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "Installer ${APPNAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "Chess Coach (GPL-3.0) - AhmadHdr Solutions; Stockfish (GPL-3.0)"

!define MUI_ICON "chess-coach.ico"
!define MUI_UNICON "chess-coach.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "welcome.bmp"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "Selamat datang di Chess Coach"
!define MUI_WELCOMEPAGE_TEXT "Installer ini akan memasang Chess Coach ${VERSION} beserta engine Stockfish.$\r$\n$\r$\nTidak perlu Rust, Visual C++ Runtime, atau program lain. Pemasangan tidak butuh hak administrator.$\r$\n$\r$\nKalau sebelumnya sudah terpasang, versi lama akan diperbarui tanpa menghapus partai, review, dan progresmu.$\r$\n$\r$\nKlik Lanjut untuk meneruskan."
!define MUI_LICENSEPAGE_TEXT_TOP "Chess Coach dan Stockfish adalah perangkat lunak bebas berlisensi GNU GPL v3."
!define MUI_LICENSEPAGE_BUTTON "Setuju"
!define MUI_FINISHPAGE_RUN "$INSTDIR\chess-coach.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Jalankan Chess Coach sekarang"
!define MUI_FINISHPAGE_TEXT "Chess Coach sudah terpasang. Pintasan ada di Desktop dan Start Menu.$\r$\n$\r$\nPindah dari PC lain? Salin folder %APPDATA%\ChessCoach dari PC lama ke lokasi yang sama di PC ini agar riwayatmu ikut."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Indonesian"

; ---------------------------------------------------------------------------

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Chess Coach membutuhkan Windows 64-bit."
    Abort
  ${EndIf}
  ; Tutup aplikasi yang sedang berjalan agar file bisa diperbarui
  nsExec::Exec 'taskkill /IM chess-coach.exe /F'
  Pop $0
FunctionEnd

; (Sejak v5.2 chess-coach.exe ditautkan statis — tidak butuh Visual C++ Runtime lagi.)

Section "Chess Coach + Stockfish (wajib)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Bersihkan tata letak lama (v4: Stockfish langsung di folder aplikasi)
  Delete "$INSTDIR\stockfish-windows-x86-64-universal.exe"
  Delete "$INSTDIR\Copying.txt"
  Delete "$INSTDIR\README-Stockfish.txt"
  File "chess-coach.exe"
  File "chess-coach.ico"
  File "LICENSE.txt"
  File "THIRD-PARTY-NOTICES.txt"
  ; Engine di subfolder engines\ — engine UCI lain bisa ditambahkan di sini
  SetOutPath "$INSTDIR\engines"
  File /r "engines\*.*"
  SetOutPath "$INSTDIR"

  WriteRegStr HKCU "Software\${APPID}" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Terdaftar di Settings > Apps
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\chess-coach.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" 120000

  ; Start Menu
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\chess-coach.exe" "" "$INSTDIR\chess-coach.ico" 0
  CreateShortcut "$SMPROGRAMS\${APPNAME}\Hapus ${APPNAME}.lnk" "$INSTDIR\uninstall.exe"
SectionEnd

Section "Pintasan di Desktop" SecDesktop
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\chess-coach.exe" "" "$INSTDIR\chess-coach.ico" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Aplikasi Chess Coach dan engine Stockfish."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Buat ikon Chess Coach di Desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ---------------------------------------------------------------------------

Section "Uninstall"
  nsExec::Exec 'taskkill /IM chess-coach.exe /F'
  Pop $0
  Delete "$INSTDIR\chess-coach.exe"
  Delete "$INSTDIR\chess-coach.ico"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  RMDir /r "$INSTDIR\engines"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Hapus ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"

  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\${APPID}"

  ${If} ${FileExists} "$APPDATA\ChessCoach\*.*"
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Hapus juga semua data Chess Coach (partai, review, drill, progres, pengaturan) di $APPDATA\ChessCoach?$\r$\n$\r$\nPilih Tidak kalau ingin menyimpannya atau memasang lagi nanti." IDNO keep
      RMDir /r "$APPDATA\ChessCoach"
    keep:
  ${EndIf}
SectionEnd
