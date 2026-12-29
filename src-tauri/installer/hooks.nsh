; Sill must leave through its guard, which gives Windows its usual look back.
; Killing both processes, as the template does, would leave the taskbar hidden.

!macro NSIS_HOOK_PREINSTALL
  InitPluginsDir
  File "/oname=$PLUGINSDIR\quit.exe" "${MAINBINARYSRCPATH}"
  ExecWait '"$PLUGINSDIR\quit.exe" --quit'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode = 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  ${Else}
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
  ${EndIf}
!macroend
