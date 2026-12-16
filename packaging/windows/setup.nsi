; The Windows installer. Installs for the current user, so it needs no
; administrator. Silent with /S. Built by packaging/pack.sh.
Unicode true
!include MUI2.nsh
!include x64.nsh
!include WinVer.nsh
!include FileFunc.nsh

!define APP "Spark Media Flyout"
!define PROGRAM "spark-mediaflyout.exe"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\SparkMediaflyout"

Name "${APP}"
OutFile "${OUT}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Programs\Spark Media Flyout"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "${APP}"
VIAddVersionKey FileDescription "${APP} Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "assets/icon.ico"
!define MUI_UNICON "assets/icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PROGRAM}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English

Var Running ; whether there was something to end

; Asks a running copy to end and waits until its file can be replaced.
!macro QUIT un
Function ${un}QuitApp
  StrCpy $Running 0
  IfFileExists "$INSTDIR\${PROGRAM}" 0 done
  ; The file of a running program cannot be opened for writing.
  ClearErrors
  FileOpen $1 "$INSTDIR\${PROGRAM}" a
  IfErrors 0 free
  StrCpy $Running 1
  ExecWait '"$INSTDIR\${PROGRAM}" quit'
  StrCpy $0 0
  again:
    ClearErrors
    FileOpen $1 "$INSTDIR\${PROGRAM}" a
    IfErrors 0 free
    IntOp $0 $0 + 1
    IntCmp $0 40 stuck
    Sleep 250
    Goto again
  stuck:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP} is still running. Quit it from the tray icon, then retry." /SD IDCANCEL IDRETRY retry
    SetErrorLevel 3
    Abort
  retry:
    StrCpy $0 0
    Goto again
  free:
    FileClose $1
  done:
FunctionEnd
!macroend
!insertmacro QUIT ""
!insertmacro QUIT "un."

Function .onInit
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${RunningX64}
    ${IfNot} ${IsNativeARM64}
      MessageBox MB_ICONSTOP "${APP} needs 64-bit Windows 10 or newer." /SD IDOK
      SetErrorLevel 2
      Abort
    ${EndIf}
  ${EndIf}
FunctionEnd

Section
  Call QuitApp
  SetOutPath "$INSTDIR"
  File "/oname=${PROGRAM}" "${EXE}"
  File "/oname=THIRD-PARTY.txt" "${NOTICES}"
  File "/oname=LICENSE.txt" "LICENSE"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Spark"
  WriteRegStr HKCU "${UNINST}" "URLInfoAbout" "https://github.com/OkayThereBud/spark-mediaflyout"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\${PROGRAM}"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" $0
  ; Otherwise the last page offers to start it.
  ${If} ${Silent}
  ${AndIf} $Running = 1
    Exec '"$INSTDIR\${PROGRAM}" --background'
  ${EndIf}
SectionEnd

Section Uninstall
  Call un.QuitApp
  Delete "$INSTDIR\${PROGRAM}"
  Delete "$INSTDIR\THIRD-PARTY.txt"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST}"
  ; "Start with the system" writes this one.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "SparkMediaflyout"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your settings?" /SD IDNO IDNO keep
    RMDir /r "$APPDATA\SparkMediaflyout"
  keep:
SectionEnd
