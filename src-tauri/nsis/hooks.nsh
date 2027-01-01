; What the uninstaller takes beyond the program itself.
;
; Tauri's own "Delete the application data" deletes the app's two data folders whole, whatever is in
; them. A dev build keeps its recordings there, and a player may keep files of their own. So that
; never runs: when the box is ticked, only what the app writes goes, by name, and a folder only once
; it's empty. A new file the app writes belongs on this list. Never delete a data folder with /r.

Var DeleteSaved

!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $DeleteSaved $DeleteAppDataCheckboxState
  StrCpy $DeleteAppDataCheckboxState 0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteSaved = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current

    ; Settings and boards.
    Delete "$APPDATA\${BUNDLEID}\settings.json"
    Delete "$APPDATA\${BUNDLEID}\settings.json.tmp"
    Delete "$APPDATA\${BUNDLEID}\settings.json.damaged"
    Delete "$APPDATA\${BUNDLEID}\plans.json"
    Delete "$APPDATA\${BUNDLEID}\plans.json.bak"
    Delete "$APPDATA\${BUNDLEID}\plans.json.tmp"
    Delete "$APPDATA\${BUNDLEID}\plans.json.damaged"
    Delete "$APPDATA\${BUNDLEID}\plans.json.unread"
    Delete "$APPDATA\${BUNDLEID}\match-in-play"
    Delete "$APPDATA\${BUNDLEID}\match-in-play.tmp"
    RMDir "$APPDATA\${BUNDLEID}"

    ; Downloads, and the web view's own files.
    Delete "$LOCALAPPDATA\${BUNDLEID}\setpack.json"
    Delete "$LOCALAPPDATA\${BUNDLEID}\stats.json"
    Delete "$LOCALAPPDATA\${BUNDLEID}\gamedata-set*.json"
    Delete "$LOCALAPPDATA\${BUNDLEID}\update.json"
    Delete "$LOCALAPPDATA\${BUNDLEID}\*.json.tmp"
    Delete "$LOCALAPPDATA\${BUNDLEID}\boards\boards-*.bin"
    Delete "$LOCALAPPDATA\${BUNDLEID}\boards\comps-*.bin"
    Delete "$LOCALAPPDATA\${BUNDLEID}\boards\samples-*.bin"
    Delete "$LOCALAPPDATA\${BUNDLEID}\boards\*.bin.tmp"
    RMDir "$LOCALAPPDATA\${BUNDLEID}\boards"
    RMDir /r "$LOCALAPPDATA\${BUNDLEID}\art"
    RMDir /r "$LOCALAPPDATA\${BUNDLEID}\EBWebView"
    RMDir "$LOCALAPPDATA\${BUNDLEID}"

    ; The logs, which kept the program's own folder from going.
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\logs\tft-buddy_r*.log"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}\logs"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}"

    ; What Tauri would have cleared beside its folders.
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
  ${EndIf}
!macroend
