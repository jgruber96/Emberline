; Emberline's additions to the Windows installer Tauri makes (NSIS).
;
; The installer reaches nothing on the network (decision 26): it does not
; download Microsoft's WebView2 runtime, which the app's window needs.
; Windows 11 comes with it, and Windows 10 is given it with Microsoft Edge.
; Where it is missing, the installer says so and stops, rather than install
; an app whose window would stay empty.
;
; The check is Microsoft's own: the runtime is installed when its `pv`
; value, in the machine's key or the user's, names a version other than
; 0.0.0.0. Source: "Distribute your app and the WebView2 Runtime",
; learn.microsoft.com/microsoft-edge/webview2/concepts/distribution,
; "Detect if a WebView2 Runtime is already installed" (read 2026-12-10).

!define EMBERLINE_WEBVIEW2_KEY "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${EMBERLINE_WEBVIEW2_KEY}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\${EMBERLINE_WEBVIEW2_KEY}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_ICONSTOP|MB_OK "${PRODUCTNAME} needs Microsoft Edge WebView2 Runtime, which is not installed on this computer.$\r$\n$\r$\nInstall it from Microsoft (search for $\"WebView2 Runtime$\"), then run this installer again." /SD IDOK
    Abort
  ${EndIf}
!macroend
