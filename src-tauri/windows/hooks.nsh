; Refresh Windows' icon cache so the taskbar and Start menu show the new icon right away
; (Windows otherwise keeps showing the icon of a previous build at the same path).
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ExecWait '"$SYSDIR\ie4uinit.exe" -show'
!macroend

; Remove the autostart entry written by tauri-plugin-autostart on uninstall.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TextFixr"
!macroend
