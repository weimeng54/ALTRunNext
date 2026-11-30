; Copyright (c) 2026 GPT-6.2 Sol
; Licensed under the MIT License. See LICENSE file in the project root for full license information.

LangString ScopeTitle ${LANG_ENGLISH} "Installation scope"
LangString ScopeTitle ${LANG_SIMPCHINESE} "选择安装范围"
LangString ScopeCurrent ${LANG_ENGLISH} "Install for me only"
LangString ScopeCurrent ${LANG_SIMPCHINESE} "仅为当前用户安装"
LangString ScopeAll ${LANG_ENGLISH} "Install for all users (requires administrator permission)"
LangString ScopeAll ${LANG_SIMPCHINESE} "为所有用户安装（需要管理员权限）"
LangString ScopeConflict ${LANG_ENGLISH} "ALTRunNext is already installed. Use the existing installation scope to upgrade it."
LangString ScopeConflict ${LANG_SIMPCHINESE} "ALTRunNext 已安装。请沿用原安装范围进行升级。"

Var InstallScope
Var CurrentInstall
Var MachineInstall
Var RequestedDirectory
Var ScopeRadio
Var ShowScope

Function SelectScope
    ${If} $InstallScope == AllUsers
        StrCpy $PreviousInstall $MachineInstall
        StrCpy $INSTDIR "$PROGRAMFILES64\ALTRunNext"
    ${Else}
        StrCpy $PreviousInstall $CurrentInstall
        StrCpy $INSTDIR "$LOCALAPPDATA\Programs\ALTRunNext"
    ${EndIf}
    ${If} $RequestedDirectory != ""
        StrCpy $INSTDIR $RequestedDirectory
    ${ElseIf} $PreviousInstall != ""
        StrCpy $INSTDIR $PreviousInstall
    ${EndIf}
FunctionEnd

Function ElevateSetup
    System::Call 'shell32::IsUserAnAdmin() i .r0'
    ${IfThen} $0 != 0 ${|} Return ${|}
    StrCpy $1 "/ALLUSERS"
    ${IfThen} ${Silent} ${|} StrCpy $1 "$1 /S" ${|}
    ${IfThen} $RequestedDirectory != "" ${|} StrCpy $1 "$1 /D=$RequestedDirectory" ${|}
    ; Relaunch the original installer. The elevated instance extracts its own payload.
    HideWindow
    nsExec::ExecToStack '"${PACKAGE_WORK}\RunningApps.exe" --elevate "$EXEPATH" "$1"'
    Pop $0
    Pop $1
    ${If} $0 == 1223
    ${AndIfNot} ${Silent}
    ${AndIf} $HWNDPARENT != 0
        ShowWindow $HWNDPARENT ${SW_SHOW}
        Abort
    ${EndIf}
    SetErrorLevel $0
    Quit
FunctionEnd

Function InitScope
    StrCpy $RequestedDirectory $INSTDIR
    ReadRegStr $CurrentInstall HKCU64 "${ARP}" "InstallLocation"
    ReadRegStr $MachineInstall HKLM64 "${ARP}" "InstallLocation"
    ${GetParameters} $0
    ClearErrors
    ${GetOptions} $0 "/ALLUSERS" $1
    ${IfNot} ${Errors}
        StrCpy $InstallScope AllUsers
    ${Else}
        ClearErrors
        ${GetOptions} $0 "/CURRENTUSER" $1
        ${IfNot} ${Errors}
            StrCpy $InstallScope CurrentUser
        ${EndIf}
    ${EndIf}
    ${If} $InstallScope == ""
        ${If} $CurrentInstall != ""
            StrCpy $InstallScope CurrentUser
        ${ElseIf} $MachineInstall != ""
            StrCpy $InstallScope AllUsers
        ${ElseIf} ${Silent}
            StrCpy $InstallScope CurrentUser
        ${Else}
            StrCpy $ShowScope 1
        ${EndIf}
    ${ElseIf} $InstallScope == AllUsers
    ${AndIf} $CurrentInstall != ""
    ${AndIf} $MachineInstall == ""
        Goto scope_conflict
    ${ElseIf} $InstallScope == CurrentUser
    ${AndIf} $MachineInstall != ""
    ${AndIf} $CurrentInstall == ""
        Goto scope_conflict
    ${EndIf}
    ClearErrors
    Call SelectScope
    ${IfThen} $InstallScope == AllUsers ${|} Call ElevateSetup ${|}
    Return
scope_conflict:
    MessageBox MB_OK|MB_ICONINFORMATION "$(ScopeConflict)" /SD IDOK
    SetErrorLevel 3
    Quit
FunctionEnd

Function ScopePage
    ${IfThen} $ShowScope != 1 ${|} Abort ${|}
    !insertmacro MUI_HEADER_TEXT "$(ScopeTitle)" ""
    nsDialogs::Create 1018
    Pop $0
    ${IfThen} $0 == error ${|} Abort ${|}
    ${NSD_CreateRadioButton} 0 10u 100% 25u "$(ScopeCurrent)"
    Pop $0
    ${NSD_CreateRadioButton} 0 39u 100% 25u "$(ScopeAll)"
    Pop $ScopeRadio
    ${If} $InstallScope == AllUsers
        ${NSD_Check} $ScopeRadio
    ${Else}
        ${NSD_Check} $0
    ${EndIf}
    nsDialogs::Show
FunctionEnd

Function ReadScope
    ${NSD_GetState} $ScopeRadio $0
    ${If} $0 == ${BST_CHECKED}
        StrCpy $InstallScope AllUsers
        Call ElevateSetup
    ${Else}
        StrCpy $InstallScope CurrentUser
    ${EndIf}
    Call SelectScope
FunctionEnd

Function un.InitScope
    ReadRegStr $0 HKLM64 "${ARP}" "InstallLocation"
    ${If} $INSTDIR != $0
        ReadRegStr $0 HKCU64 "${ARP}" "InstallLocation"
        ${If} $INSTDIR != $0
            MessageBox MB_OK|MB_ICONSTOP "$(Destination)" /SD IDOK
            SetErrorLevel 3
            Quit
        ${EndIf}
        StrCpy $InstallScope CurrentUser
        Return
    ${EndIf}
    StrCpy $InstallScope AllUsers
    System::Call 'shell32::IsUserAnAdmin() i .r0'
    ${IfThen} $0 != 0 ${|} Return ${|}
    StrCpy $1 ""
    ${IfThen} ${Silent} ${|} StrCpy $1 "/S" ${|}
    ${IfThen} $Purge != 0 ${|} StrCpy $1 "$1 /PURGEUSERDATA" ${|}
    ; The first instance is running from NSIS's temporary uninstall copy.
    nsExec::ExecToStack '"${PACKAGE_WORK}\RunningApps.exe" --elevate "$INSTDIR\Uninstall.exe" "$1"'
    Pop $0
    Pop $1
    SetErrorLevel $0
    Quit
FunctionEnd
