Unicode True
!include "MUI2.nsh"

Name "Sweep"
OutFile "..\dist\Sweep-Setup.exe"
InstallDir "$PROGRAMFILES64\Sweep"
InstallDirRegKey HKLM "Software\Sweep" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\logo.ico"
!define MUI_UNICON "..\assets\logo.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\sweep.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Run Sweep"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Sweep (required)" SecMain
    SetOutPath "$INSTDIR"
    File "..\dist\staging\sweep.exe"
    File "..\assets\logo.ico"

    CreateDirectory "$SMPROGRAMS\Sweep"
    CreateShortCut "$SMPROGRAMS\Sweep\Sweep.lnk" "$INSTDIR\sweep.exe" "" "$INSTDIR\logo.ico" 0 SW_SHOWNORMAL "" "Sweep"
    CreateShortCut "$DESKTOP\Sweep.lnk" "$INSTDIR\sweep.exe" "" "$INSTDIR\logo.ico" 0 SW_SHOWNORMAL "" "Sweep"

    WriteUninstaller "$INSTDIR\uninstall.exe"
    WriteRegStr HKLM "Software\Sweep" "InstallDir" "$INSTDIR"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "DisplayName" "Sweep"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "UninstallString" "$INSTDIR\uninstall.exe"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "QuietUninstallString" "$INSTDIR\uninstall.exe /S"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "DisplayIcon" "$INSTDIR\logo.ico"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "Publisher" "Sweep"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "DisplayVersion" "0.1.2"
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "NoModify" 1
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep" "NoRepair" 1
SectionEnd

Section "Uninstall"
    Delete "$DESKTOP\Sweep.lnk"
    Delete "$SMPROGRAMS\Sweep\Sweep.lnk"
    RMDir "$SMPROGRAMS\Sweep"
    Delete "$INSTDIR\sweep.exe"
    Delete "$INSTDIR\logo.ico"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sweep"
    DeleteRegKey HKLM "Software\Sweep"
SectionEnd
