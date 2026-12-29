; The look of the Windows installer: dark, with one page to start, one while it works and one at
; the end. Tauri's own template stays in use. This file only replaces the macros of its pages, so
; updating, repairing and removing work as Tauri made them.

!include LogicLib.nsh
!include nsDialogs.nsh
!include WinMessages.nsh

!define SPOX_DIR "${__FILEDIR__}"
!define SPOX_BG "111214"
!define SPOX_TEXT "ECEEF2"
!define SPOX_MUTED "989DA8"
; COLORREF, so blue comes first.
!define SPOX_ACCENT_BGR 0xE8D938
!define SPOX_TRACK_BGR 0x2E2A26
!define SPOX_BG_BGR 0x141211

!define MUI_BGCOLOR "${SPOX_BG}"
!define MUI_TEXTCOLOR "${SPOX_TEXT}"
!define MUI_INSTFILESPAGE_COLORS "${SPOX_MUTED} ${SPOX_BG}"
!define MUI_UNICON "${SPOX_DIR}\..\icons\icon.ico"
!define MUI_CUSTOMFUNCTION_GUIINIT SpoxGuiInit
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.SpoxGuiInit

Var SpoxPage
Var SpoxControl
Var SpoxPath
Var SpoxShortcut
Var SpoxTitleFont
Var SpoxInstalled
Var SpoxWasPassive
Var SpoxWasUpdate

SetFont "Segoe UI" 9

LangString spoxTagline 1055 "Hafif ve hızlı Spotify istemcisi"
LangString spoxTagline 1033 "A light and fast Spotify client"
LangString spoxInstall 1055 "Kur"
LangString spoxInstall 1033 "Install"
LangString spoxUpdate 1055 "Güncelle"
LangString spoxUpdate 1033 "Update"
LangString spoxAgain 1055 "Yeniden kur"
LangString spoxAgain 1033 "Reinstall"
LangString spoxFolder 1055 "Kurulum yeri"
LangString spoxFolder 1033 "Install location"
LangString spoxChange 1055 "Değiştir"
LangString spoxChange 1033 "Change"
LangString spoxShortcut 1055 "Masaüstüne kısayol koy"
LangString spoxShortcut 1033 "Add a desktop shortcut"
LangString spoxWorking 1055 "Kuruluyor"
LangString spoxWorking 1033 "Installing"
LangString spoxDone 1055 "Spox hazır"
LangString spoxDone 1033 "Spox is ready"
LangString spoxDoneText 1055 "Giriş yapıp dinlemeye başlayabilirsin."
LangString spoxDoneText 1033 "Sign in and start listening."
LangString spoxOpen 1055 "Spox'u aç"
LangString spoxOpen 1033 "Open Spox"
LangString spoxRemoveTitle 1055 "Spox kaldırılsın mı?"
LangString spoxRemoveTitle 1033 "Remove Spox?"
LangString spoxRemoveText 1055 "Dilediğin zaman yeniden kurabilirsin."
LangString spoxRemoveText 1033 "You can install it again at any time."
LangString spoxRemove 1055 "Kaldır"
LangString spoxRemove 1033 "Remove"
LangString spoxRemoveData 1055 "İndirilen şarkıları, ayarları ve Soloist'i de sil"
LangString spoxRemoveData 1033 "Also delete downloaded songs, settings and Soloist"
LangString spoxRemoving 1055 "Kaldırılıyor"
LangString spoxRemoving 1033 "Removing"
LangString spoxRemoved 1055 "Spox kaldırıldı"
LangString spoxRemoved 1033 "Spox was removed"
LangString spoxClose 1055 "Kapat"
LangString spoxClose 1033 "Close"

; Shared by installer and uninstaller.
!macro SPOX_DARK_CONTROL handle
  System::Call 'uxtheme::SetWindowTheme(p ${handle}, w "DarkMode_Explorer", p 0)'
  SetCtlColors ${handle} "${SPOX_TEXT}" "${SPOX_BG}"
!macroend

!macro SPOX_HIDE id
  GetDlgItem $SpoxControl $HWNDPARENT ${id}
  ShowWindow $SpoxControl ${SW_HIDE}
!macroend

; NSIS turns the close button off while it works.
!macro SPOX_ALLOW_CLOSE
  System::Call 'user32::GetSystemMenu(p $HWNDPARENT, i 0) p .r0'
  System::Call 'user32::EnableMenuItem(p r0, i 0xF060, i 0)'
!macroend

; ---------------------------------------------------------------- pages

!macroundef MUI_PAGE_WELCOME
!macro MUI_PAGE_WELCOME
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  !insertmacro MUI_PAGE_INIT
  Page custom SpoxStartPage SpoxStartLeave
  !insertmacro SPOX_PAGE_FUNCTIONS ""
  !insertmacro SPOX_START_FUNCTIONS
!macroend

; The folder is chosen on the first page. What is left to do here is ending the trick of
; SpoxStartLeave.
!macroundef MUI_PAGE_DIRECTORY
!macro MUI_PAGE_DIRECTORY
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  Page custom SpoxAfterReinstallPage
!macroend

!macroundef MUI_PAGE_INSTFILES
!macro MUI_PAGE_INSTFILES
  !insertmacro MUI_PAGE_INIT
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW SpoxWorkingShow
  !insertmacro MUI_PAGEDECLARATION_INSTFILES
  !insertmacro SPOX_WORKING_FUNCTION "" "$(spoxWorking)"
!macroend

!macroundef MUI_PAGE_FINISH
!macro MUI_PAGE_FINISH
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  Page custom SpoxDonePage SpoxDoneLeave
  !insertmacro SPOX_DONE_FUNCTIONS
!macroend

!macroundef MUI_UNPAGE_CONFIRM
!macro MUI_UNPAGE_CONFIRM
  !undef MUI_PAGE_CUSTOMFUNCTION_SHOW
  !undef MUI_PAGE_CUSTOMFUNCTION_LEAVE
  !undef MUI_PAGE_CUSTOMFUNCTION_PRE
  !insertmacro MUI_UNPAGE_INIT
  UninstPage custom un.SpoxStartPage un.SpoxStartLeave
  !insertmacro SPOX_PAGE_FUNCTIONS "un."
  !insertmacro SPOX_UNINSTALL_FUNCTIONS
!macroend

!macroundef MUI_UNPAGE_INSTFILES
!macro MUI_UNPAGE_INSTFILES
  !insertmacro MUI_UNPAGE_INIT
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW un.SpoxWorkingShow
  !insertmacro MUI_PAGEDECLARATION_INSTFILES
  !insertmacro SPOX_WORKING_FUNCTION "un." "$(spoxRemoving)"
  UninstPage custom un.SpoxDonePage
!macroend

; ---------------------------------------------------------------- installer

; The functions are macros because they use variables that the template declares after this file.
; `UN` is `un.` in the uninstaller, which cannot call functions of the installer.

!macro SPOX_PAGE_FUNCTIONS UN
Function ${UN}SpoxGuiInit
  ; Windows 10 and later: dark buttons, dark title bar.
  System::Call 'uxtheme::#135(i 2)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  ; Windows 11: border and title bar in the colors of the window, not in the user's accent
  ; color.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 34, *i ${SPOX_TRACK_BGR}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i ${SPOX_BG_BGR}, i 4)'
  ; No icon and no text in the title bar. The taskbar still shows both.
  System::Call 'uxtheme::SetWindowThemeAttribute(p $HWNDPARENT, i 1, *l 0x300000003, i 8)'
  ; Only the close button. Without this a maximize button is there that does nothing.
  ${NSD_RemoveStyle} $HWNDPARENT 0x30000
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i 0, i 0, i 0, i 0, i 0x37)'
  SetCtlColors $HWNDPARENT "${SPOX_TEXT}" "${SPOX_BG}"
  !insertmacro SPOX_HIDE 1028
  !insertmacro SPOX_HIDE 1256
  !insertmacro SPOX_HIDE 1035
  !insertmacro SPOX_HIDE 1036
  !insertmacro SPOX_HIDE 1045
  GetDlgItem $SpoxControl $HWNDPARENT 1
  !insertmacro SPOX_DARK_CONTROL $SpoxControl
  GetDlgItem $SpoxControl $HWNDPARENT 2
  !insertmacro SPOX_DARK_CONTROL $SpoxControl
  GetDlgItem $SpoxControl $HWNDPARENT 3
  !insertmacro SPOX_DARK_CONTROL $SpoxControl
  !insertmacro SPOX_HIDE 1034
  !insertmacro SPOX_HIDE 1037
  !insertmacro SPOX_HIDE 1038
  !insertmacro SPOX_HIDE 1039
  !insertmacro SPOX_HIDE 1046
  CreateFont $SpoxTitleFont "Segoe UI Semibold" 18 600

  InitPluginsDir
  System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .r0'
  ${If} $0 >= 180
    File "/oname=$PLUGINSDIR\logo.bmp" "${SPOX_DIR}\logo-200.bmp"
  ${ElseIf} $0 >= 156
    File "/oname=$PLUGINSDIR\logo.bmp" "${SPOX_DIR}\logo-175.bmp"
  ${ElseIf} $0 >= 132
    File "/oname=$PLUGINSDIR\logo.bmp" "${SPOX_DIR}\logo-150.bmp"
  ${ElseIf} $0 >= 108
    File "/oname=$PLUGINSDIR\logo.bmp" "${SPOX_DIR}\logo-125.bmp"
  ${Else}
    File "/oname=$PLUGINSDIR\logo.bmp" "${SPOX_DIR}\logo-100.bmp"
  ${EndIf}
FunctionEnd

; An empty page with the logo, the title from the stack and the text below it from the stack.
Function ${UN}SpoxNewPage
  !insertmacro SPOX_HIDE 3
  nsDialogs::Create 1044
  Pop $SpoxPage
  SetCtlColors $SpoxPage "${SPOX_TEXT}" "${SPOX_BG}"

  nsDialogs::CreateControl STATIC ${WS_CHILD}|${WS_VISIBLE}|${SS_BITMAP}|${SS_CENTERIMAGE} 0 0 18u 100% 58u ""
  Pop $SpoxControl
  SetCtlColors $SpoxControl "" "${SPOX_BG}"
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\logo.bmp", i ${IMAGE_BITMAP}, i 0, i 0, i ${LR_LOADFROMFILE}) p .r0'
  SendMessage $SpoxControl ${STM_SETIMAGE} ${IMAGE_BITMAP} $0

  Pop $0
  ${NSD_CreateLabel} 0 82u 100% 20u $0
  Pop $SpoxControl
  ${NSD_AddStyle} $SpoxControl ${SS_CENTER}
  SendMessage $SpoxControl ${WM_SETFONT} $SpoxTitleFont 1
  SetCtlColors $SpoxControl "${SPOX_TEXT}" "${SPOX_BG}"

  Pop $0
  ${NSD_CreateLabel} 0 104u 100% 12u $0
  Pop $SpoxControl
  ${NSD_AddStyle} $SpoxControl ${SS_CENTER}
  SetCtlColors $SpoxControl "${SPOX_MUTED}" "${SPOX_BG}"
FunctionEnd
!macroend

!macro SPOX_WORKING_FUNCTION UN TITLE
; Turns the inner dialog of NSIS into the same page, with its status text and its progress bar.
Function ${UN}SpoxWorkingShow
  !insertmacro SPOX_HIDE 3
  !insertmacro SPOX_HIDE 1
  StrCpy $SpoxPage $mui.InstFilesPage
  SetCtlColors $SpoxPage "${SPOX_TEXT}" "${SPOX_BG}"
  ShowWindow $mui.InstFilesPage.Log ${SW_HIDE}
  ShowWindow $mui.InstFilesPage.ShowLogButton ${SW_HIDE}

  ; Position and size of a page like the others.
  System::Call '*(i, i, i, i) p .r9'
  GetDlgItem $SpoxControl $HWNDPARENT 1044
  System::Call 'user32::GetWindowRect(p $SpoxControl, p r9)'
  System::Call 'user32::MapWindowPoints(p 0, p $HWNDPARENT, p r9, i 2)'
  System::Call '*$9(i .r1, i .r2, i .r3, i .r4)'
  IntOp $3 $3 - $1
  IntOp $4 $4 - $2
  System::Call 'user32::SetWindowPos(p $SpoxPage, p 0, i r1, i r2, i r3, i r4, i 0x14)'
  ; Dialog units to pixels: 18 and 58 for the logo, 82 and 20 for the title.
  System::Call '*$9(i 18, i 58, i 82, i 20)'
  System::Call 'user32::MapDialogRect(p $HWNDPARENT, p r9)'
  System::Call '*$9(i, i .r2, i, i .r4)'
  System::Free $9
  ; $2 is 58 and $4 is 20 vertical units now, the rest follows from the 20.
  IntOp $5 $4 * 18
  IntOp $5 $5 / 20
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i ${WS_CHILD}|${WS_VISIBLE}|${SS_BITMAP}|${SS_CENTERIMAGE}, i 0, i r5, i r3, i r2, p $SpoxPage, p 0, p 0, p 0) p .r6'
  SetCtlColors $6 "" "${SPOX_BG}"
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\logo.bmp", i ${IMAGE_BITMAP}, i 0, i 0, i ${LR_LOADFROMFILE}) p .r7'
  SendMessage $6 ${STM_SETIMAGE} ${IMAGE_BITMAP} $7

  IntOp $5 $4 * 82
  IntOp $5 $5 / 20
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "${TITLE}", i ${WS_CHILD}|${WS_VISIBLE}|${SS_CENTER}, i 0, i r5, i r3, i r4, p $SpoxPage, p 0, p 0, p 0) p .r6'
  SendMessage $6 ${WM_SETFONT} $SpoxTitleFont 1
  SetCtlColors $6 "${SPOX_TEXT}" "${SPOX_BG}"

  ; A thin bar of 60 % of the width, and what is going on below it.
  IntOp $1 $3 / 5
  IntOp $6 $1 * 3
  IntOp $5 $4 * 118
  IntOp $5 $5 / 20
  IntOp $7 $4 / 6
  System::Call 'uxtheme::SetWindowTheme(p $mui.InstFilesPage.ProgressBar, w " ", w " ")'
  ${NSD_RemoveExStyle} $mui.InstFilesPage.ProgressBar 0x20000
  SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBARCOLOR} 0 ${SPOX_ACCENT_BGR}
  SendMessage $mui.InstFilesPage.ProgressBar ${PBM_SETBKCOLOR} 0 ${SPOX_TRACK_BGR}
  System::Call 'user32::SetWindowPos(p $mui.InstFilesPage.ProgressBar, p 0, i r1, i r5, i r6, i r7, i 0x34)'
  IntOp $5 $4 * 128
  IntOp $5 $5 / 20
  ${NSD_AddStyle} $mui.InstFilesPage.Text ${SS_CENTER}
  SetCtlColors $mui.InstFilesPage.Text "${SPOX_MUTED}" "${SPOX_BG}"
  System::Call 'user32::SetWindowPos(p $mui.InstFilesPage.Text, p 0, i r1, i r5, i r6, i r4, i 0x14)'
FunctionEnd
!macroend

!macro SPOX_START_FUNCTIONS
Function SpoxStartPage
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}

  ReadRegStr $SpoxInstalled SHCTX "${UNINSTKEY}" "DisplayVersion"
  StrCpy $1 "$(spoxTagline)"
  StrCpy $2 "$(spoxInstall)"
  ${If} $SpoxInstalled == "${VERSION}"
    StrCpy $1 "${VERSION}"
    StrCpy $2 "$(spoxAgain)"
  ${ElseIf} $SpoxInstalled != ""
    StrCpy $1 "$SpoxInstalled  →  ${VERSION}"
    StrCpy $2 "$(spoxUpdate)"
  ${EndIf}
  Push $1
  Push "${PRODUCTNAME}"
  Call SpoxNewPage
  GetDlgItem $SpoxControl $HWNDPARENT 1
  SendMessage $SpoxControl ${WM_SETTEXT} 0 "STR:$2"

  ${NSD_CreateLabel} 24u 139u 60u 10u "$(spoxFolder)"
  Pop $SpoxControl
  SetCtlColors $SpoxControl "${SPOX_MUTED}" "${SPOX_BG}"
  nsDialogs::CreateControl STATIC ${__NSD_Label_STYLE}|${SS_NOPREFIX} ${__NSD_Label_EXSTYLE} 86u 139u -160u 10u ""
  Pop $SpoxPath
  Call SpoxShowPath
  SetCtlColors $SpoxPath "${SPOX_TEXT}" "${SPOX_BG}"
  ${NSD_CreateButton} -70u 136u 46u 15u "$(spoxChange)"
  Pop $SpoxControl
  !insertmacro SPOX_DARK_CONTROL $SpoxControl
  ${NSD_OnClick} $SpoxControl SpoxChooseFolder

  ; The theme draws the text of a checkbox in black. So only its box is shown, and a label next to
  ; it. Screen readers still find the text on the checkbox.
  ${NSD_CreateCheckBox} 24u 158u 9u 10u "$(spoxShortcut)"
  Pop $SpoxShortcut
  !insertmacro SPOX_DARK_CONTROL $SpoxShortcut
  ${NSD_CreateLabel} 37u 159u 200u 10u "$(spoxShortcut)"
  Pop $SpoxControl
  SetCtlColors $SpoxControl "${SPOX_TEXT}" "${SPOX_BG}"
  ${NSD_AddStyle} $SpoxControl ${SS_NOTIFY}
  ${NSD_OnClick} $SpoxControl SpoxToggleShortcut
  ; An update does not bring back a shortcut that was deleted.
  ${If} $SpoxInstalled == ""
  ${OrIf} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
    ${NSD_Check} $SpoxShortcut
  ${EndIf}

  nsDialogs::Show
FunctionEnd

Function SpoxChooseFolder
  Pop $0
  nsDialogs::SelectFolderDialog "$(spoxFolder)" "$INSTDIR"
  Pop $0
  ${If} $0 != "error"
    ; Never straight into a folder that holds other things: removing Spox cleans up there.
    ${GetFileName} $0 $1
    ${If} $1 != "${PRODUCTNAME}"
      StrCpy $1 $0 1 -1
      ${If} $1 == "\"
        StrCpy $0 $0 -1
      ${EndIf}
      StrCpy $0 "$0\${PRODUCTNAME}"
    ${EndIf}
    StrCpy $INSTDIR $0
    Call SpoxShowPath
  ${EndIf}
FunctionEnd

; Shortens a long path in the middle. SS_PATHELLIPSIS would do that too, but it sometimes shows
; nothing at all.
Function SpoxShowPath
  System::Call 'shlwapi::PathCompactPathExW(w .r0, w "$INSTDIR", i 46, i 0)'
  ${NSD_SetText} $SpoxPath $0
FunctionEnd

Function SpoxToggleShortcut
  Pop $0
  SendMessage $SpoxShortcut ${BM_CLICK} 0 0
FunctionEnd

Function SpoxStartLeave
  ${NSD_GetState} $SpoxShortcut $SpoxShortcut
  ; Tauri's next page asks whether to remove the old version first. As in an automatic update, it
  ; decides that without asking: only a version from the .msi is removed.
  StrCpy $SpoxWasPassive $PassiveMode
  StrCpy $SpoxWasUpdate $UpdateMode
  StrCpy $PassiveMode 1
  StrCpy $UpdateMode 1
FunctionEnd

Function SpoxAfterReinstallPage
  ${If} $SpoxPage != ""
    StrCpy $PassiveMode $SpoxWasPassive
    StrCpy $UpdateMode $SpoxWasUpdate
  ${EndIf}
  Abort
FunctionEnd
!macroend

!macro SPOX_DONE_FUNCTIONS
Function SpoxDonePage
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  Push "$(spoxDoneText)"
  Push "$(spoxDone)"
  Call SpoxNewPage
  GetDlgItem $SpoxControl $HWNDPARENT 1
  SendMessage $SpoxControl ${WM_SETTEXT} 0 "STR:$(spoxOpen)"
  ShowWindow $SpoxControl ${SW_SHOW}
  GetDlgItem $SpoxControl $HWNDPARENT 2
  SendMessage $SpoxControl ${WM_SETTEXT} 0 "STR:$(spoxClose)"
  EnableWindow $SpoxControl 1
  !insertmacro SPOX_ALLOW_CLOSE
  nsDialogs::Show
FunctionEnd

Function SpoxDoneLeave
  Call RunMainBinary
FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $PassiveMode <> 1
  ${AndIfNot} ${Silent}
    ${If} $SpoxShortcut = ${BST_CHECKED}
      Call CreateOrUpdateDesktopShortcut
    ${EndIf}
    SetAutoClose true
  ${EndIf}
!macroend

; ---------------------------------------------------------------- uninstaller

!macro SPOX_UNINSTALL_FUNCTIONS
Function un.SpoxStartPage
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
  Push "$(spoxRemoveText)"
  Push "$(spoxRemoveTitle)"
  Call un.SpoxNewPage
  GetDlgItem $SpoxControl $HWNDPARENT 1
  SendMessage $SpoxControl ${WM_SETTEXT} 0 "STR:$(spoxRemove)"

  ${NSD_CreateCheckBox} 24u 139u 9u 10u "$(spoxRemoveData)"
  Pop $DeleteAppDataCheckbox
  !insertmacro SPOX_DARK_CONTROL $DeleteAppDataCheckbox
  ${NSD_CreateLabel} 37u 140u -60u 22u "$(spoxRemoveData)"
  Pop $SpoxControl
  SetCtlColors $SpoxControl "${SPOX_TEXT}" "${SPOX_BG}"
  ${NSD_AddStyle} $SpoxControl ${SS_NOTIFY}
  ${NSD_OnClick} $SpoxControl un.SpoxToggleData
  ${If} $DeleteAppDataCheckboxState = 1 ; Pre-checked by `/DELETEAPPDATA`
    ${NSD_Check} $DeleteAppDataCheckbox
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function un.SpoxToggleData
  Pop $0
  SendMessage $DeleteAppDataCheckbox ${BM_CLICK} 0 0
FunctionEnd

Function un.SpoxStartLeave
  ${NSD_GetState} $DeleteAppDataCheckbox $DeleteAppDataCheckboxState
FunctionEnd

Function un.SpoxDonePage
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}
  Push ""
  Push "$(spoxRemoved)"
  Call un.SpoxNewPage
  !insertmacro SPOX_HIDE 2
  GetDlgItem $SpoxControl $HWNDPARENT 1
  SendMessage $SpoxControl ${WM_SETTEXT} 0 "STR:$(spoxClose)"
  ShowWindow $SpoxControl ${SW_SHOW}
  !insertmacro SPOX_ALLOW_CLOSE
  nsDialogs::Show
FunctionEnd
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The terminal command, see `cli.rs`.
  ${If} $UpdateMode <> 1
    Delete "$LOCALAPPDATA\Microsoft\WindowsApps\spox.cmd"
    ; See `discord_link.rs`.
    DeleteRegKey HKCU "Software\Classes\discord-1583620956705001607"
  ${EndIf}
  ; Tauri only knows the folder of the browser. The rest of Spox's data is here.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\audio"
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\covers"
    RMDir /r "$LOCALAPPDATA\${PRODUCTNAME}\soloist"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\spox_cache.db*"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\spox*.log"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
  SetAutoClose true
!macroend
