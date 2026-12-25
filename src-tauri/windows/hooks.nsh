; What Linea's installer does besides Tauri's (tauri.bundle-windows.conf.json.in, `installerHooks`).
; - It installs the Visual C++ runtime when the machine lacks it: CrispASR, downloaded on first use, imports it and does
;   not ship it, and so the translators. The app itself opens without it (src-tauri/build.rs). (WINDOWS_RUNTIME_DLLS, crates/linea-sync/src/asr/mod.rs; the same names, scripts/release/nsis-hook.test.ts).
; - Uninstalled with "delete the app data", it takes Linea's own folders too: Tauri's takes only those named by the identifier.
!include "x64.nsh"

; How many of the DLLs the 64-bit System32 lacks. The installer is a 32-bit program: without the switch it would see SysWOW64.
!macro LINEA_COUNT_MISSING COUNT
  StrCpy ${COUNT} 0
  ${DisableX64FSRedirection}
  IfFileExists "$SYSDIR\MSVCP140.dll" +2
    IntOp ${COUNT} ${COUNT} + 1
  IfFileExists "$SYSDIR\VCRUNTIME140.dll" +2
    IntOp ${COUNT} ${COUNT} + 1
  IfFileExists "$SYSDIR\VCRUNTIME140_1.dll" +2
    IntOp ${COUNT} ${COUNT} + 1
  IfFileExists "$SYSDIR\VCOMP140.dll" +2
    IntOp ${COUNT} ${COUNT} + 1
  ${EnableX64FSRedirection}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  !insertmacro LINEA_COUNT_MISSING $0
  ; Who said no as they installed it is not asked again at each new version, which comes by itself.
  ${If} $0 > 0
  ${AndIf} $UpdateMode <> 1
    ; It asks for the administrator, which this installer is not: only "runas" shows the question. No exit code comes back,
    ; so what counts is whether the DLLs are there now, the app's own rule.
    ExecShellWait "runas" "$INSTDIR\vc_redist.x64.exe" "/install /quiet /norestart"
    !insertmacro LINEA_COUNT_MISSING $0
    ; (/SD answers for a silent install, /S. A passive one, /P, would wait for a hand.)
    ${If} $0 > 0
    ${AndIf} $PassiveMode <> 1
      MessageBox MB_OK|MB_ICONINFORMATION "Linea is installed, but the Microsoft Visual C++ runtime is not. Lyrics will show; only their audio sync and their translation need it." /SD IDOK
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\vc_redist.x64.exe"
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    ; The cache (the speech model is in it), then the settings and the queue. The folders above them go only when empty.
    RMDir /r "$LOCALAPPDATA\linea\Linea"
    RMDir "$LOCALAPPDATA\linea"
    RMDir /r "$APPDATA\linea\Linea"
    RMDir "$APPDATA\linea"
  ${EndIf}
!macroend
