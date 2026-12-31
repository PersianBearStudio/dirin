; Dirin - offline Windows installer
; Output: dist/setup.exe  (single name, no second copy)
; Build:  bash packaging/build-windows-installer.sh
;         (or: makensis /DVERSION=2.0.0 packaging/windows/dirin.nsi)

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define APPNAME   "Dirin"
!ifndef VERSION
!define VERSION   "2.0.0"
!endif
!define PUBLISHER "PersianBearStudio"
!define APPKEY    "Software\Dirin"

Name "${APPNAME} ${VERSION}"
OutFile "..\..\dist\setup.exe"
InstallDir "$PROGRAMFILES64\Dirin"
InstallDirRegKey HKLM "${APPKEY}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
SetCompressorDictSize 32
ShowInstDetails show
ShowUninstDetails show
BrandingText "${APPNAME} ${VERSION}"
Icon "dirin.ico"
UninstallIcon "dirin.ico"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName"     "${APPNAME}"
VIAddVersionKey /LANG=1033 "FileDescription" "Dirin Windows installer"
VIAddVersionKey /LANG=1033 "FileVersion"     "${VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion"  "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright"  "${PUBLISHER}"

; ------------------------------------------------------------------ UI
!define MUI_ABORTWARNING
!define MUI_ICON   "dirin.ico"
!define MUI_UNICON "dirin.ico"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Farsi"
!insertmacro MUI_LANGUAGE "English"

; ------------------------------------------------------------- helpers
Var WgFound
Var WgExit
Var WgWasSkipped
Var WgLog
Var WgSignal

Function .onInit
  SetShellVarContext all
  StrCpy $WgFound "0"
  StrCpy $WgWasSkipped "0"
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "این نصب‌کننده فقط برای ویندوز ۶۴بیتی است."
    Abort
  ${EndIf}
FunctionEnd

; Is WireGuard already here?
; Signals, in order: a WireGuardTunnel$* service key, or the wireguard.exe binary
; inside Program Files. The MSI registration key is advisory only and never
; decides anything, so a missing/odd registry read can never stop the install.
; A bare "Program Files\WireGuard" folder is deliberately NOT a signal.
Function DetectWireGuard
  StrCpy $WgFound "0"
  StrCpy $WgSignal ""
  ; 1) service keys named WireGuardTunnel$* (read the registry directly: sc.exe
  ;    is not guaranteed to be usable, e.g. under Wine)
  StrCpy $0 0
  enum:
    EnumRegKey $1 HKLM "System\CurrentControlSet\Services" $0
    StrCmp $1 "" enum_done
    StrCpy $2 $1 16
    StrCmp $2 "WireGuardTunnel$$" wg_found_service
    IntOp $0 $0 + 1
    Goto enum
  enum_done:
  ; 2) the WireGuard binary itself
  IfFileExists "$PROGRAMFILES64\WireGuard\wireguard.exe" wg_found_file
  IfFileExists "$PROGRAMFILES\WireGuard\wireguard.exe" wg_found_file
  ; 3) MSI product registration: advisory, never required
  ReadRegStr $1 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\WireGuard" "DisplayName"
  StrCmp $1 "" wg_notfound
  StrCpy $WgSignal "registry"
  Goto wg_found
wg_found_service:
  StrCpy $WgSignal "service"
  Goto wg_found
wg_found_file:
  StrCpy $WgSignal "wireguard.exe"
wg_found:
  StrCpy $WgFound "1"
  DetailPrint "WireGuard از قبل موجود بود؛ به آن دست نمی‌زنیم."
wg_notfound:
FunctionEnd

; Install the bundled MSI only when WireGuard is not already there.
Function InstallWireGuard
  Call DetectWireGuard
  ${If} $WgFound == "1"
    DetailPrint "به WireGuard دست نمی‌زنیم: نه نصب دوباره، نه بستن تونل، نه تغییر تنظیمات."
    FileWrite $WgLog "wireguard=already-present (left untouched)$\r$\n"
    FileWrite $WgLog "wireguard-signal=$WgSignal$\r$\n"
    FileWrite $WgLog "msi-exec=no$\r$\n"
    StrCpy $WgWasSkipped "1"
    Goto done
  ${EndIf}

  DetailPrint "WireGuard نصب نشده است؛ نسخهٔ همراه بسته نصب می‌شود ..."
  InitPluginsDir
  File "/oname=$PLUGINSDIR\wireguard.msi" "..\..\build\wireguard-amd64-1.1.1.msi"
  ClearErrors
  ExecWait '"$SYSDIR\msiexec.exe" /i "$PLUGINSDIR\wireguard.msi" /qn /norestart' $WgExit
  FileWrite $WgLog "wireguard=bundled-1.1.1 msi-exit=$WgExit$\r$\n"
  FileWrite $WgLog "msi-exec=yes$\r$\n"
  ${If} $WgExit != "0"
    DetailPrint "نصب WireGuard با کد $WgExit تمام شد؛ فایل‌های Dirin باز هم نصب می‌شوند."
    DetailPrint "اگر تونل کار نکرد، WireGuard را دستی نصب کن."
  ${EndIf}
done:
FunctionEnd

; ---------------------------------------------------------------- install
Section "Dirin" SecMain
  SectionIn RO
  SetShellVarContext all
  SetOutPath "$INSTDIR"

  FileOpen $WgLog "$INSTDIR\install-log.txt" w
  FileWrite $WgLog "dirin ${VERSION}$\r$\n"

  DetailPrint "کپی فایل‌های Dirin ..."
  File "/oname=dirin.exe"        "..\..\build\windows\dirin.exe"
  File "/oname=dirin-helper.exe" "..\..\build\windows\dirin-helper.exe"
  File "/oname=dirin-mcp.exe"    "..\..\build\windows\dirin-mcp.exe"
  File "/oname=README-fa.txt"    "..\..\packaging\windows\README-fa.txt"
  File "/oname=OFL-Vazirmatn.txt" "..\..\crates\dirin-app\assets\fonts\OFL.txt"
  File "/oname=dirin.ico"        "dirin.ico"

  Call InstallWireGuard

  ; Uninstaller
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Registry
  WriteRegStr HKLM "${APPKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${APPKEY}" "Version"    "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "DisplayName"     "Dirin"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "DisplayVersion"  "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "Publisher"       "${PUBLISHER}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "DisplayIcon"     "$INSTDIR\dirin.ico"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin" "NoRepair" 1

  ; Shortcuts (ASCII names: readable on every Windows codepage)
  CreateShortCut "$DESKTOP\Dirin.lnk" "$INSTDIR\dirin.exe" "" "$INSTDIR\dirin.ico" 0 SW_SHOWNORMAL "" "Dirin"
  CreateDirectory "$SMPROGRAMS\Dirin"
  CreateShortCut "$SMPROGRAMS\Dirin\Dirin.lnk" "$INSTDIR\dirin.exe" "" "$INSTDIR\dirin.ico" 0
  CreateShortCut "$SMPROGRAMS\Dirin\Dirin Guide (Farsi).lnk" "$INSTDIR\README-fa.txt"
  CreateShortCut "$SMPROGRAMS\Dirin\Uninstall Dirin.lnk" "$INSTDIR\Uninstall.exe"

  FileWrite $WgLog "shortcuts=desktop+startmenu$\r$\n"
  FileClose $WgLog
SectionEnd

; -------------------------------------------------------------- uninstall
Section "Uninstall"
  SetShellVarContext all
  Delete "$DESKTOP\Dirin.lnk"
  Delete "$SMPROGRAMS\Dirin\Dirin.lnk"
  Delete "$SMPROGRAMS\Dirin\Dirin Guide (Farsi).lnk"
  Delete "$SMPROGRAMS\Dirin\Uninstall Dirin.lnk"
  RMDir  "$SMPROGRAMS\Dirin"

  Delete "$INSTDIR\dirin.exe"
  Delete "$INSTDIR\dirin-helper.exe"
  Delete "$INSTDIR\dirin-mcp.exe"
  Delete "$INSTDIR\Dirin-Client.ps1"
  Delete "$INSTDIR\Dirin-Client.bat"
  Delete "$INSTDIR\README-fa.txt"
  Delete "$INSTDIR\OFL-Vazirmatn.txt"
  Delete "$INSTDIR\dirin.ico"
  Delete "$INSTDIR\install-log.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir  "$INSTDIR"

  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dirin"
  DeleteRegKey HKLM "${APPKEY}"
  ; WireGuard is left installed on purpose: the user may use it elsewhere.
SectionEnd
