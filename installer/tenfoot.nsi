; Tenfoot installer (plan-amendments "Installer", "Windows updater, signed").
; One per-user installer for the Rust build: tenfoot.exe (Slint), launcherd.exe,
; launcherctl.exe and their files. No admin rights, no WebView2. Build it with
; installer\build.ps1, which signs when a code-signing certificate is set and
; says so when it is not.
;
;   makensis /DSTAGE=<folder> /DVERSION=<x.y.z> /DOUTFILE=<exe> [/DSIGN_SCRIPT=<cmd>] [/DTESTBUILD] tenfoot.nsi
;
; STAGE holds what `npm run dist` prepares (installer\README.md).
;
; Install (%LOCALAPPDATA%\Programs\Tenfoot unless /D=<folder>):
;   checks what it needs (MISSING: <what>  How to fix: <how>), stops a running
;   Tenfoot, keeps this installer and the one of the version it replaces in
;   versions\ (the updater's "go back"), copies the files, writes the uninstall
;   entry under HKCU and a Start menu shortcut. The last page starts the setup
;   wizard; a silent install (/S) does not.
; Update mode (/S /UPDATE, run by launcherd's updater): the same, then starts
;   launcherd.exe again, also when the install failed.
; Uninstall: shell mode and start at sign-in off first (launcherctl, then a
;   safety net), then the files, the shortcut, the registry entries and the
;   updater's downloads. Settings, apps and sign-ins are kept unless the person
;   says yes, or /PURGE is given.
; TESTBUILD (build checks only): no registry, no shortcut, no other program
;   stopped or started, nothing outside the install folder touched.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef STAGE
  !define STAGE "..\dist\tenfoot"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\dist\Tenfoot-Setup-${VERSION}.exe"
!endif

!define APP "Tenfoot"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenfoot"
!define WINLOGON_KEY "Software\Microsoft\Windows NT\CurrentVersion\Winlogon"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define UNINSTALLER "Uninstall Tenfoot.exe"
!define VERSION_FILE "tenfoot-version.txt"
!define LOG "$TEMP\Tenfoot-install.log"

; Signing (installer\build.ps1 passes SIGN_SCRIPT only when a certificate is set).
; %1 is the file to sign; the uninstaller is signed before it is packed (NSIS 3.08+).
!ifdef SIGN_SCRIPT
  !finalize '"${SIGN_SCRIPT}" "%1"' = 0
  !uninstfinalize '"${SIGN_SCRIPT}" "%1"' = 0
!endif

Name "${APP}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Tenfoot"
!ifndef TESTBUILD
  InstallDirRegKey HKCU "Software\Tenfoot" "InstallDir"
!endif
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "${APP} contributors"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "StrFunc.nsh"
!include "WinVer.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!ifndef TESTBUILD
  ${UnStrStr}
!endif

Var UpdateMode
Var Purge

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\logo\tenfoot.ico"
!define MUI_UNICON "..\assets\logo\tenfoot.ico"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Start Tenfoot setup now"
!define MUI_FINISHPAGE_RUN_FUNCTION StartSetupWizard

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; MISSING: <what>  How to fix: <how> (CONTRIBUTING.md): in the details, in
; %TEMP%\Tenfoot-install.log (also for silent installs) and in a message box
; (skipped in silent mode).
!macro Missing WHAT HOW
  DetailPrint "MISSING: ${WHAT}  How to fix: ${HOW}"
  ClearErrors
  FileOpen $9 "${LOG}" a
  ${IfNot} ${Errors}
    FileSeek $9 0 END
    FileWrite $9 "MISSING: ${WHAT}  How to fix: ${HOW}$\r$\n"
    FileClose $9
  ${EndIf}
  MessageBox MB_ICONEXCLAMATION|MB_OK "MISSING: ${WHAT}$\r$\n$\r$\nHow to fix: ${HOW}" /SD IDOK
!macroend

; ---------------------------------------------------------------- install

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $UpdateMode "1"
  ${EndIf}
  ; What Tenfoot needs: 64-bit Windows 10 or 11.
  ${IfNot} ${RunningX64}
    !insertmacro Missing "64-bit Windows" "Tenfoot runs on 64-bit Windows 10 or 11. Install a 64-bit Windows on this PC."
    SetErrorLevel 3
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    !insertmacro Missing "Windows 10 or newer" "Update this PC to Windows 10 or 11 (or Windows 10 IoT Enterprise LTSC), then run the installer again."
    SetErrorLevel 3
    Abort
  ${EndIf}
  ; Windows PowerShell 5.1 runs the setup wizard's checks and helper installs.
  ; Without it Tenfoot still starts; the wizard says what it could not check.
  ${IfNot} ${FileExists} "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
    !insertmacro Missing "Windows PowerShell 5.1 (powershell.exe)" "Turn on the Windows PowerShell feature (Settings, Optional features); the setup wizard's checks need it."
  ${EndIf}
FunctionEnd

!ifndef TESTBUILD
Function StopRunning
  ; An update replaces running files: stop this user's copies first.
  nsExec::ExecToLog 'taskkill /F /IM launcherd.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM tenfoot.exe'
  Pop $0
  Sleep 500
FunctionEnd
!endif

Function StartSetupWizard
  !ifndef TESTBUILD
    ; The daemon starts the launcher window, which opens the setup wizard.
    Exec '"$INSTDIR\launcherd.exe" --setup'
  !endif
FunctionEnd

; Update mode: Tenfoot comes back, whether the install worked or not.
Function RestartAfterUpdate
  !ifndef TESTBUILD
    ${If} $UpdateMode == "1"
      Exec '"$INSTDIR\launcherd.exe"'
    ${EndIf}
  !endif
FunctionEnd

Function .onInstSuccess
  Call RestartAfterUpdate
FunctionEnd

Function .onInstFailed
  Call RestartAfterUpdate
FunctionEnd

; versions\ keeps two installers: this one and the one of the version it
; replaces, so the updater can go back (launcherd: update::previous_version).
Function KeepVersions
  StrCpy $R9 ""
  ClearErrors
  FileOpen $0 "$INSTDIR\${VERSION_FILE}" r
  ${IfNot} ${Errors}
    FileRead $0 $R9 32
    FileClose $0
  ${EndIf}
  CreateDirectory "$INSTDIR\versions"
  FindFirst $1 $2 "$INSTDIR\versions\Tenfoot-Setup-*.exe"
  ${DoWhile} $2 != ""
    ${If} $2 != "Tenfoot-Setup-$R9.exe"
    ${AndIf} $2 != "Tenfoot-Setup-${VERSION}.exe"
      Delete "$INSTDIR\versions\$2"
    ${EndIf}
    FindNext $1 $2
  ${Loop}
  FindClose $1
  ; Going back runs a kept installer from versions\ itself: nothing to copy then.
  ${If} "$EXEPATH" != "$INSTDIR\versions\Tenfoot-Setup-${VERSION}.exe"
    CopyFiles /SILENT /FILESONLY "$EXEPATH" "$INSTDIR\versions\Tenfoot-Setup-${VERSION}.exe"
  ${EndIf}
FunctionEnd

Section "Tenfoot" SecMain
  SectionIn RO
  !ifndef TESTBUILD
    Call StopRunning
  !endif
  SetOutPath "$INSTDIR"
  Call KeepVersions

  File "${STAGE}\tenfoot.exe"
  File "${STAGE}\launcherd.exe"
  File "${STAGE}\launcherctl.exe"
  SetOutPath "$INSTDIR\licenses"
  File "${STAGE}\licenses\*.txt"
  File "${STAGE}\licenses\*.html"
  SetOutPath "$INSTDIR\setup"
  File "${STAGE}\setup\*.ps1"
  File "${STAGE}\setup\*.psm1"
  SetOutPath "$INSTDIR\resources"
  File "${STAGE}\resources\catalog.json"
  SetOutPath "$INSTDIR\resources\icons"
  File "${STAGE}\resources\icons\*.svg"
  SetOutPath "$INSTDIR\resources\logos"
  File "${STAGE}\resources\logos\*.gz"
  SetOutPath "$INSTDIR\themes\default"
  File "${STAGE}\themes\default\LICENSES.md"
  SetOutPath "$INSTDIR\themes\default\wallpapers"
  File "${STAGE}\themes\default\wallpapers\*.jpg"
  SetOutPath "$INSTDIR"

  FileOpen $0 "$INSTDIR\${VERSION_FILE}" w
  FileWrite $0 "${VERSION}"
  FileClose $0

  WriteUninstaller "$INSTDIR\${UNINSTALLER}"
  !ifndef TESTBUILD
    WriteRegStr HKCU "Software\Tenfoot" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\tenfoot.exe"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $0
    CreateShortCut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\launcherd.exe" "" "$INSTDIR\tenfoot.exe" 0
  !endif
SectionEnd

; -------------------------------------------------------------- uninstall

Function un.onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/PURGE" $R1
  ${IfNot} ${Errors}
    StrCpy $Purge "1"
  ${EndIf}
FunctionEnd

!ifndef TESTBUILD
; Removes every value of the Run key whose command points into the install folder.
Function un.RemoveRunEntries
  StrCpy $R0 0
  loop:
    EnumRegValue $R1 HKCU "${RUN_KEY}" $R0
    StrCmp $R1 "" done
    ReadRegStr $R2 HKCU "${RUN_KEY}" $R1
    ${UnStrStr} $R3 $R2 "$INSTDIR"
    ${If} $R3 != ""
      DetailPrint "Removing start-up entry $R1"
      DeleteRegValue HKCU "${RUN_KEY}" $R1
    ${Else}
      IntOp $R0 $R0 + 1
    ${EndIf}
    Goto loop
  done:
FunctionEnd
!endif

Section "Uninstall"
  ; Refuse to delete a folder that is not Tenfoot's (e.g. after /D=C:\).
  StrCpy $0 "$INSTDIR" "" -7
  ${If} $0 != "Tenfoot"
    MessageBox MB_ICONSTOP|MB_OK "This uninstaller is not in a Tenfoot folder ($INSTDIR). Nothing was removed." /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}

  !ifndef TESTBUILD
    ; 1. Give the desktop back and stop starting Tenfoot at sign-in (acceptance test T22).
    DetailPrint "Turning shell mode off..."
    nsExec::ExecToLog '"$INSTDIR\launcherctl.exe" shell off'
    Pop $1
    DetailPrint "Turning start at sign-in off..."
    nsExec::ExecToLog '"$INSTDIR\launcherctl.exe" autolaunch off'
    Pop $2

    ; 2. Safety net, in case launcherctl failed or the daemon was broken: remove
    ;    anything of this user's that still starts the launcher from this folder.
    ReadRegStr $3 HKCU "${WINLOGON_KEY}" "Shell"
    ${UnStrStr} $4 $3 "$INSTDIR"
    ${If} $4 != ""
      DetailPrint "Removing the Tenfoot shell setting (Explorer comes back at the next sign-in)"
      DeleteRegValue HKCU "${WINLOGON_KEY}" "Shell"
    ${EndIf}
    Call un.RemoveRunEntries
    nsExec::ExecToLog `powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { @($$_.Actions | Where-Object { $$_.Execute -like '$INSTDIR\*' }).Count -gt 0 } | Unregister-ScheduledTask -Confirm:$$false"`
    Pop $5
    ${If} $1 != "0"
    ${OrIf} $2 != "0"
      ; Shell Launcher (some Windows editions) can only be undone with admin rights.
      MessageBox MB_ICONEXCLAMATION|MB_OK "Tenfoot could not confirm that shell mode and start at sign-in are off (codes $1, $2). The per-user settings were removed anyway.$\r$\n$\r$\nIf this computer used Shell Launcher, an administrator must turn it off for this account." /SD IDOK
    ${EndIf}

    ; 3. Stop it.
    nsExec::ExecToLog 'taskkill /F /IM launcherd.exe'
    Pop $0
    nsExec::ExecToLog 'taskkill /F /IM tenfoot.exe'
    Pop $0
    Sleep 500
    Delete "$SMPROGRAMS\${APP}.lnk"
    DeleteRegKey HKCU "${UNINST_KEY}"
    DeleteRegKey HKCU "Software\Tenfoot"
  !endif

  ; 4. The files, and the updater's downloads (nothing of the family's).
  RMDir /r "$INSTDIR"
  !ifndef TESTBUILD
    RMDir /r "$LOCALAPPDATA\tv-launcher\updates"

    ; 5. Settings, tiles, icons and browser sign-ins are kept unless asked
    ;    (/PURGE, or Yes; a silent uninstall without /PURGE keeps them).
    ${If} $Purge == "1"
      Goto purge
    ${EndIf}
    MessageBox MB_YESNO|MB_ICONQUESTION "Also delete Tenfoot's settings, apps and sign-ins?$\r$\n$\r$\nChoose No to keep them for a later reinstall." /SD IDNO IDNO keep
    purge:
      RMDir /r "$APPDATA\tv-launcher"
      RMDir /r "$LOCALAPPDATA\tv-launcher"
    keep:
  !endif
SectionEnd
