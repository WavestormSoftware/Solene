; The Windows installer: one file, no internet, no administrator. Build it with
; dist/build-windows.sh, which passes VERSION, TREE and OUT.
;
; /S        ask nothing, as an update does
; /RESTART  open Solene again at the end
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

Name "Solene"
OutFile "${OUT}"
RequestExecutionLevel user
; Always this folder: an update replaces it as a whole.
InstallDir "$LOCALAPPDATA\Programs\Solene"
ShowInstDetails nevershow
ShowUninstDetails nevershow
ManifestDPIAware true
BrandingText " "

VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Solene"
VIAddVersionKey FileDescription "Solene Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey CompanyName "Wavestorm Software"
VIAddVersionKey LegalCopyright "Mozilla Public License 2.0"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${ART}"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${ART}"
!define MUI_WELCOMEPAGE_TITLE "Solene ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "A calm web browser.$\r$\n$\r$\nSolene is installed for you alone and needs no administrator. Your bookmarks and settings stay when you install a newer version.$\r$\n$\r$\n$_CLICK"
!define MUI_FINISHPAGE_TITLE "Solene is ready"
!define MUI_FINISHPAGE_TEXT "You find it in the Start menu."
!define MUI_FINISHPAGE_RUN "$INSTDIR\bin\solene.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Solene"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!define CLASS "Software\Classes\SoleneHTML"
!define CLIENT "Software\Clients\StartMenuInternet\Solene"
!define REMOVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Solene"
!define CHANGED 0x08000000

; Two at once would delete each other's files.
!macro OnlyOne
    System::Call 'kernel32::CreateMutex(p 0, i 1, t "SoleneSetup") p .r8 ?e'
    Pop $9
    ${If} $9 = 183 ; ERROR_ALREADY_EXISTS
        MessageBox MB_ICONEXCLAMATION "Another installation of Solene is still going on." /SD IDOK
        SetErrorLevel 2
        Quit
    ${EndIf}
!macroend

Function .onInit
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Solene"
    ${IfNot} ${RunningX64}
    ${OrIfNot} ${AtLeastWin10}
        MessageBox MB_ICONSTOP "Solene needs a 64-bit Windows 10 or newer." /SD IDOK
        Abort
    ${EndIf}
    !insertmacro OnlyOne
FunctionEnd

; Open Solene again if it closed for this, also when nothing was installed.
Function Reopen
    SetOutPath "$PROFILE"
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/RESTART" $1
    ${IfNot} ${Errors}
        Exec '"$INSTDIR\bin\solene.exe" --restarted'
    ${EndIf}
FunctionEnd

Function GiveUp
    SetOutPath "$TEMP"
    RMDir /r "$INSTDIR.new"
    Call Reopen
    SetErrorLevel 2
    Quit
FunctionEnd

Function un.GiveUp
    SetErrorLevel 2
    Quit
FunctionEnd

; Rename FROM to TO, for up to TIMES half seconds: a virus scanner can hold a
; new file for a moment. Sets the error flag when it stays impossible.
!macro Move FROM TO TIMES
    StrCpy $R0 0
    ${Do}
        ClearErrors
        Rename "${FROM}" "${TO}"
        ${IfNot} ${Errors}
            ${ExitDo}
        ${EndIf}
        IntOp $R0 $R0 + 1
        ${If} $R0 >= ${TIMES}
            SetErrors
            ${ExitDo}
        ${EndIf}
        Sleep 500
    ${Loop}
!macroend

; Windows refuses to rename a folder with a program that runs, so moving the
; old one aside is also the check that Solene is closed.
!macro MoveAside un
Function ${un}MoveAside
    ${IfNot} ${FileExists} "$INSTDIR\*.*"
        Return
    ${EndIf}
    RMDir /r "$INSTDIR.old"
    again:
    ; An update starts while Solene is still closing.
    !insertmacro Move "$INSTDIR" "$INSTDIR.old" 60
    ${If} ${Errors}
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Solene, or a program that it opened, is still running. Close it to go on." /SD IDCANCEL IDRETRY again
        Call ${un}GiveUp
    ${EndIf}
FunctionEnd
!macroend
!insertmacro MoveAside ""
!insertmacro MoveAside "un."

Section
    ; Left by an installation that went wrong: the only copy there is.
    ${IfNot} ${FileExists} "$INSTDIR\*.*"
    ${AndIf} ${FileExists} "$INSTDIR.old\*.*"
        Rename "$INSTDIR.old" "$INSTDIR"
    ${EndIf}
    ; First everything next to the old version, then two renames. Until then
    ; the old one works.
    RMDir /r "$INSTDIR.new"
    SetOutPath "$INSTDIR.new"
    ClearErrors
    File /r "${TREE}/*.*"
    WriteUninstaller "$INSTDIR.new\uninstall.exe"
    SetOutPath "$TEMP"
    ${If} ${Errors}
        MessageBox MB_ICONSTOP "The files can't be written. Is the disk full?" /SD IDOK
        Call GiveUp
    ${EndIf}

    Call MoveAside
    !insertmacro Move "$INSTDIR.new" "$INSTDIR" 20
    ${If} ${Errors}
        ${If} ${FileExists} "$INSTDIR.old\*.*"
            !insertmacro Move "$INSTDIR.old" "$INSTDIR" 20
            ${If} ${Errors}
                MessageBox MB_ICONSTOP "The new version can't be put in place. The old one is in $INSTDIR.old." /SD IDOK
            ${Else}
                MessageBox MB_ICONSTOP "The new version can't be put in place. The old one is back." /SD IDOK
            ${EndIf}
        ${Else}
            MessageBox MB_ICONSTOP "Solene can't be put in $INSTDIR." /SD IDOK
        ${EndIf}
        Call GiveUp
    ${EndIf}
    RMDir /r "$INSTDIR.old"

    ; Shortcuts start Solene in this folder. Not in its own, which Windows can't
    ; replace while a program that Solene opened still works in it.
    SetOutPath "$PROFILE"
    ; A shortcut that somebody removed stays away when this is an update.
    ReadRegStr $0 HKCU "${REMOVE}" "DisplayVersion"
    ${If} $0 == ""
        CreateShortcut "$DESKTOP\Solene.lnk" "$INSTDIR\bin\solene.exe"
    ${EndIf}
    CreateShortcut "$SMPROGRAMS\Solene.lnk" "$INSTDIR\bin\solene.exe"

    WriteRegStr HKCU "${CLASS}" "" "Solene Document"
    WriteRegStr HKCU "${CLASS}\DefaultIcon" "" "$INSTDIR\bin\solene.exe,0"
    WriteRegStr HKCU "${CLASS}\Application" "ApplicationName" "Solene"
    WriteRegStr HKCU "${CLASS}\shell\open\command" "" '"$INSTDIR\bin\solene.exe" --link "%1"'
    WriteRegStr HKCU "${CLIENT}" "" "Solene"
    WriteRegStr HKCU "${CLIENT}\DefaultIcon" "" "$INSTDIR\bin\solene.exe,0"
    WriteRegStr HKCU "${CLIENT}\shell\open\command" "" '"$INSTDIR\bin\solene.exe"'
    WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationName" "Solene"
    WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationIcon" "$INSTDIR\bin\solene.exe,0"
    WriteRegStr HKCU "${CLIENT}\Capabilities" "ApplicationDescription" "A calm web browser"
    WriteRegStr HKCU "${CLIENT}\Capabilities\StartMenu" "StartMenuInternet" "Solene"
    WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "http" "SoleneHTML"
    WriteRegStr HKCU "${CLIENT}\Capabilities\URLAssociations" "https" "SoleneHTML"
    WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".htm" "SoleneHTML"
    WriteRegStr HKCU "${CLIENT}\Capabilities\FileAssociations" ".html" "SoleneHTML"
    WriteRegStr HKCU "Software\RegisteredApplications" "Solene" "${CLIENT}\Capabilities"

    WriteRegStr HKCU "${REMOVE}" "DisplayName" "Solene"
    WriteRegStr HKCU "${REMOVE}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${REMOVE}" "DisplayIcon" "$INSTDIR\bin\solene.exe,0"
    WriteRegStr HKCU "${REMOVE}" "Publisher" "Wavestorm Software"
    WriteRegStr HKCU "${REMOVE}" "URLInfoAbout" "https://github.com/WavestormSoftware/Solene"
    WriteRegStr HKCU "${REMOVE}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${REMOVE}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${REMOVE}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${REMOVE}" "NoModify" 1
    WriteRegDWORD HKCU "${REMOVE}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${REMOVE}" "EstimatedSize" $0
    System::Call 'shell32::SHChangeNotify(i ${CHANGED}, i 0, p 0, p 0)'
SectionEnd

Function .onInstSuccess
    Call Reopen
FunctionEnd

Function un.onInit
    ; Nothing else may end up in the commands that remove a folder.
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Solene"
    !insertmacro OnlyOne
FunctionEnd

Section "Uninstall"
    SetOutPath "$TEMP"
    Call un.MoveAside
    RMDir /r "$INSTDIR.old"
    Delete "$SMPROGRAMS\Solene.lnk"
    Delete "$DESKTOP\Solene.lnk"
    DeleteRegKey HKCU "${CLASS}"
    DeleteRegKey HKCU "${CLIENT}"
    DeleteRegValue HKCU "Software\RegisteredApplications" "Solene"
    DeleteRegKey HKCU "${REMOVE}"
    System::Call 'shell32::SHChangeNotify(i ${CHANGED}, i 0, p 0, p 0)'
SectionEnd
