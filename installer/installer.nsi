Unicode true
!include "MUI2.nsh"

!define APP_NAME "Ghyna Rust"
!define APP_EXE "GhynaRust.exe"
!define VERSION "1.1.1526"
!define PUBLISHER "Ghyna Rust"

Name "${APP_NAME}"
OutFile "..\dist\GhynaRust_${VERSION}_x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\GhynaRust"
InstallDirRegKey HKCU "Software\GhynaRust" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File "..\target\release\${APP_EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "Software\GhynaRust" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust" "NoRepair" 1

  CreateDirectory "$SMPROGRAMS\Ghyna Rust"
  CreateShortCut "$SMPROGRAMS\Ghyna Rust\Ghyna Rust.lnk" "$INSTDIR\${APP_EXE}"
  CreateShortCut "$SMPROGRAMS\Ghyna Rust\Uninstall Ghyna Rust.lnk" "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Ghyna Rust\Ghyna Rust.lnk"
  Delete "$SMPROGRAMS\Ghyna Rust\Uninstall Ghyna Rust.lnk"
  RMDir "$SMPROGRAMS\Ghyna Rust"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\GhynaRust"
  DeleteRegKey HKCU "Software\GhynaRust"
SectionEnd
