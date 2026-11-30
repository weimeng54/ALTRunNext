; Copyright (c) 2026 GPT-6.1 Sol
; Licensed under the MIT License. See LICENSE file in the project root for full license information.

LangString WaitTitle ${LANG_ENGLISH} "ALTRunNext is running"
LangString WaitTitle ${LANG_SIMPCHINESE} "ALTRunNext 正在运行"
LangString WaitHint ${LANG_ENGLISH} "Save your work and exit the listed copies from the tray. Setup will continue automatically."
LangString WaitHint ${LANG_SIMPCHINESE} "请保存正在编辑的启动项，并从托盘退出下列程序。全部退出后将自动继续安装。"
Var WaitPaths

Function CheckRunning
    nsExec::ExecToStack '"${PACKAGE_WORK}\RunningApps.exe" "$INSTDIR\ALTRunNext.exe" "${PACKAGE_WORK}\running.txt"'
    Pop $0
    Pop $1
    ${If} $0 != 0
    ${AndIf} $0 != 32
        MessageBox MB_ICONSTOP|MB_OK "$(Failed)$\r$\n$1" /SD IDOK
        SetErrorLevel 1
        Quit
    ${EndIf}
FunctionEnd

Function ShowPaths
    FileOpen $1 "${PACKAGE_WORK}\running.txt" r
    FileSeek $1 2 SET ; UTF-16LE BOM
    SendMessage $WaitPaths ${WM_SETREDRAW} 0 0
    ${NSD_SetText} $WaitPaths ""
    ClearErrors
    ${Do}
        FileReadUTF16LE $1 $2
        ${IfThen} ${Errors} ${|} ${ExitDo} ${|}
        SendMessage $WaitPaths ${EM_REPLACESEL} 0 "STR:$2"
    ${Loop}
    FileClose $1
    SendMessage $WaitPaths ${EM_SETSEL} 0 0
    SendMessage $WaitPaths ${EM_SCROLLCARET} 0 0
    SendMessage $WaitPaths ${WM_SETREDRAW} 1 0
    System::Call 'user32::InvalidateRect(p $WaitPaths, p 0, i 0)'
FunctionEnd

Function PollRunning
    Call CheckRunning
    ${If} $0 == 32
        ${IfThen} $1 != "unchanged" ${|} Call ShowPaths ${|}
    ${Else}
        ${NSD_KillTimer} PollRunning
        GetDlgItem $1 $HWNDPARENT 1
        EnableWindow $1 1
        System::Call 'user32::PostMessageW(p $HWNDPARENT, i 0x408, p 1, p 0)' ; WM_NOTIFY_OUTER_NEXT
    ${EndIf}
FunctionEnd

Function RunningPage
    Call CheckRunning
    ${IfThen} $0 == 0 ${|} Abort ${|}
    !insertmacro MUI_HEADER_TEXT "$(WaitTitle)" ""
    nsDialogs::Create 1018
    Pop $0
    ${NSD_CreateLabel} 0 0 100% 30u "$(WaitHint)"
    Pop $0
    nsDialogs::CreateControl EDIT \
        "${WS_CHILD}|${WS_VISIBLE}|${WS_TABSTOP}|${ES_MULTILINE}|${ES_READONLY}|${WS_VSCROLL}" \
        "${WS_EX_CLIENTEDGE}" 0 32u 100% -32u ""
    Pop $WaitPaths
    Call ShowPaths
    GetDlgItem $1 $HWNDPARENT 1
    EnableWindow $1 0
    GetDlgItem $1 $HWNDPARENT 3
    EnableWindow $1 0
    ${NSD_CreateTimer} PollRunning 1200
    nsDialogs::Show
FunctionEnd
