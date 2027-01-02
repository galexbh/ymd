; ymd NSIS installer hooks (bundle.windows.nsis.installerHooks).
;
; The cookie-bridge host registration (HKCU ...\NativeMessagingHosts\com.ymd.cookies) is written
; by ymd itself on every launch (core/src/auth/native_registry.rs); the uninstaller removes it here.
;
; The Chrome Web Store external-extension keys make Chrome, Brave and Edge offer
; «ymd Cookies» on their next start. They are written while YMD_STORE_EXTENSION is defined,
; which mirrors STORE_EXTENSION_ENABLED in native_registry.rs. Keep both lists in sync with
; that file (a unit test checks it).
;
; With the checkbox of the data, ymd itself removes what is its own (docs/specs/desinstalar.md,
; src/remove.rs): Tauri would delete the whole folder, with the videos somebody has in it, and
; would leave the keys and the tools. The texts are in Spanish.nsh and English.nsh.

!define YMD_STORE_EXTENSION

; 1 when everything goes, and not only the program
Var YmdRemovesAll
; " --keep-keys" once the person said that the keys stay
Var YmdKeepKeys
; what `ymd --remove-everything` answered (`Outcome::code`)
Var YmdAnswer

!macro NSIS_HOOK_POSTINSTALL
  !ifdef YMD_STORE_EXTENSION
    WriteRegStr HKCU "Software\Google\Chrome\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi" "update_url" "https://clients2.google.com/service/update2/crx"
    WriteRegStr HKCU "Software\BraveSoftware\Brave-Browser\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi" "update_url" "https://clients2.google.com/service/update2/crx"
    WriteRegStr HKCU "Software\Microsoft\Edge\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi" "update_url" "https://clients2.google.com/service/update2/crx"
  !endif
!macroend

; Goes on when ymd removed what is its own, or when the person said to go on without it. If not, it
; stops the uninstaller, with the program in its place. In silence nobody can say so: it stops.
!macro YmdRemoveEverything
  StrCpy $YmdRemovesAll 1
  StrCpy $YmdKeepKeys ""
  ymd_remove:
  DetailPrint "$(ymdRemoving)"
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-everything$YmdKeepKeys' $YmdAnswer
  ${If} ${Errors}
    StrCpy $YmdAnswer "it did not start"
  ${EndIf}
  ${Switch} $YmdAnswer
    ${Case} 0 ; nothing is left
    ${Case} 6 ; only the keys, as the person said
      ${Break}
    ${Case} 7 ; something that is not known to be of ymd
      MessageBox MB_OK|MB_ICONINFORMATION "$(ymdSomethingStays)" /SD IDOK
      ${Break}
    ${Case} 2 ; ymd is open: nothing was touched
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(ymdStillOpen)" /SD IDCANCEL IDRETRY ymd_remove
      Abort "$(ymdStaysInstalled)"
    ${Case} 3 ; the keychain
      MessageBox MB_ABORTRETRYIGNORE|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(ymdKeysLeft)" /SD IDABORT IDRETRY ymd_remove IDIGNORE ymd_keep_keys
      Abort "$(ymdStaysInstalled)"
    ${Default} ; files were left, the folder is not the one of ymd, or ymd could not do it
      MessageBox MB_ABORTRETRYIGNORE|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(ymdSomethingLeft)" /SD IDABORT IDRETRY ymd_remove IDIGNORE ymd_removed
      Abort "$(ymdStaysInstalled)"
  ${EndSwitch}
  Goto ymd_removed
  ymd_keep_keys:
  StrCpy $YmdKeepKeys " --keep-keys"
  Goto ymd_remove
  ymd_removed:
  ; Tauri would delete now the whole folder of the data.
  StrCpy $DeleteAppDataCheckboxState 0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Tauri does it after this, and nothing goes while ymd is open.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro YmdRemoveEverything
  ${EndIf}

  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.ymd.cookies"
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.ymd.cookies"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.ymd.cookies"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.ymd.cookies"
  DeleteRegKey HKCU "Software\Vivaldi\NativeMessagingHosts\com.ymd.cookies"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Only the installer writes them: they go once there is no going back.
  DeleteRegKey HKCU "Software\Google\Chrome\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi"
  DeleteRegKey HKCU "Software\Microsoft\Edge\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi"

  ${If} $YmdRemovesAll = 1
    ; Where it was installed and in which language, as Tauri does with its checkbox.
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
  ${EndIf}
!macroend
