; Anka kurulum ekleri (Tauri NSIS şablonunun kancaları).
!macro NSIS_HOOK_POSTINSTALL
  RMDir /r "$INSTDIR\guncelleme"
  ; Uygulama içi güncelleme: bitince Anka'yı yeniden aç. ExecShell, yönetici izni isteyen programı da açabilir.
  ${GetOptions} $CMDLINE "/ANKAYENIDEN" $R9
  ${IfNot} ${Errors}
    ExecShell "open" "$INSTDIR\anka.exe" "--guncellendi"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN Anka /F'
    Pop $0
    nsExec::Exec '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="Anka Mobil"'
    Pop $0
  ${EndIf}
  RMDir /r "$INSTDIR\guncelleme"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Uygulama içinden kaldırılınca Anka kapanırken dosyaları kısa süre kilitli kalır: kapanana kadar yeniden dene.
  ${If} $UpdateMode <> 1
    StrCpy $R8 0
    ${Do}
      Delete "$INSTDIR\anka.exe"
      Delete "$INSTDIR\WebView2Loader.dll"
      ${IfNot} ${FileExists} "$INSTDIR\anka.exe"
      ${AndIfNot} ${FileExists} "$INSTDIR\WebView2Loader.dll"
        ${ExitDo}
      ${EndIf}
      Sleep 500
      IntOp $R8 $R8 + 1
    ${LoopUntil} $R8 >= 30
    RMDir "$INSTDIR"
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$LOCALAPPDATA\Anka"
    ; Arayüz motoru da kapanırken kendi klasörünü bir süre tutar.
    StrCpy $R8 0
    ${DoWhile} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\*.*"
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}"
      Sleep 500
      IntOp $R8 $R8 + 1
      ${If} $R8 >= 20
        ${ExitDo}
      ${EndIf}
    ${Loop}
  ${EndIf}
!macroend
