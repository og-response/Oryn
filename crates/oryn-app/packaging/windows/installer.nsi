Unicode true
!include "MUI2.nsh"

Name "Oryn"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Oryn"
InstallDirRegKey HKCU "Software\Oryn" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Oryn.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Oryn"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Oryn installer"
VIAddVersionKey "LegalCopyright" "AGPL-3.0-only"

Section "Oryn"
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "/oname=Oryn.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Oryn" "InstallDir" "$INSTDIR"
  CreateShortCut "$SMPROGRAMS\Oryn.lnk" "$INSTDIR\Oryn.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "DisplayName" "Oryn"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "Publisher" "Kaventro"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "DisplayIcon" "$INSTDIR\Oryn.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn" "NoRepair" 1
SectionEnd

; Both are off unless chosen, and Settings in Oryn turns them on and off later. The program
; writes the keys itself, so that there is one place that knows how to take them back.
Section /o "Open in Oryn in the menu of folders"
  ExecWait '"$INSTDIR\Oryn.exe" --oryn-explorer menu' $0
  StrCmp $0 "0" +2
  DetailPrint "Oryn could not add itself to the menu of folders"
SectionEnd

Section /o "Open folders with Oryn"
  ExecWait '"$INSTDIR\Oryn.exe" --oryn-explorer open-folders' $0
  StrCmp $0 "0" +2
  DetailPrint "Oryn could not make itself the program for folders"
SectionEnd

Section "Uninstall"
  ; Gives folders back to what opened them before, while the program is still there.
  IfFileExists "$INSTDIR\Oryn.exe" 0 explorer_done
  ClearErrors
  ExecWait '"$INSTDIR\Oryn.exe" --oryn-explorer remove' $0
  IfErrors explorer_failed
  StrCmp $0 "0" explorer_done
explorer_failed:
  ; A silent uninstall stops here, so that the program stays to try again.
  MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "Oryn could not give folders back to Explorer. Uninstall anyway?" /SD IDCANCEL IDOK explorer_done
  Abort
explorer_done:
  Delete "$INSTDIR\Oryn.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Oryn.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Oryn"
  DeleteRegValue HKCU "Software\Oryn" "InstallDir"
  ; What could not be taken back stays noted.
  DeleteRegKey /ifempty HKCU "Software\Oryn"
SectionEnd
