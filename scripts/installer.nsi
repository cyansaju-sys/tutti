; Instalador de Tutti para Windows: de un clic, para el usuario y sin permisos de administrador. Quita la app
; Electron anterior si está (tus ajustes en %APPDATA%\tutti no se tocan).
;
; Argumentos: /S (sin ventana), --updated (lo pasa la app Electron al actualizarse: también sin ventana) y
; --force-run (abrir Tutti al terminar).
;
; Lo llama scripts/windows.sh con /DVERSION, /DSOURCE (la carpeta a instalar), /DOUTPUT y /DICON.
Unicode true
!include LogicLib.nsh
!include FileFunc.nsh
!include WinMessages.nsh

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tutti"
; La clave de la app Electron: UUID v5 de su appId, como lo calcula electron-builder.
!define OLD "6b82d58b-efb7-5094-b60d-96ff11459fcf"
!define OLD_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD}"

Name "Tutti"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\TuttiApp"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "${ICON}"
UninstallIcon "${ICON}"
ShowInstDetails nevershow
AutoCloseWindow true
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; ACTION: add o remove. La carpeta llega por entorno, así sus comillas o apóstrofos no rompen el comando. El PATH
; se cambia con PowerShell, leído sin expandir: las funciones de cadena de NSIS lo cortan a 1024 caracteres.
!macro tuttiPath ACTION
  System::Call 'Kernel32::SetEnvironmentVariable(t "TUTTI_BIN", t "$INSTDIR\bin")'
  nsExec::Exec `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$d = $$env:TUTTI_BIN; $$k = Get-Item 'HKCU:\Environment'; $$old = [string]$$k.GetValue('Path', '', 'DoNotExpandEnvironmentNames'); $$parts = @($$old -split ';' | Where-Object { $$_ -and $$_ -ne $$d }); if ('${ACTION}' -eq 'add') { $$parts += $$d }; $$new = $$parts -join ';'; if ($$new -ne $$old) { Set-ItemProperty 'HKCU:\Environment' -Name Path -Value $$new -Type ExpandString }"`
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
!macroend

Function .onInit
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "--updated" $1
  ${IfNot} ${Errors}
    SetSilent silent
  ${EndIf}
FunctionEnd

; La app que pide la actualización se está cerrando: se espera hasta que suelte su ejecutable.
Function waitForApp
  StrCpy $1 0
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\tutti.exe"
      Return
    ${EndIf}
    ClearErrors
    Delete "$INSTDIR\tutti.exe"
    ${IfNot} ${Errors}
      Return
    ${EndIf}
    Sleep 500
    IntOp $1 $1 + 1
  ${LoopUntil} $1 >= 60
  MessageBox MB_OK|MB_ICONEXCLAMATION "Cierra Tutti y vuelve a ejecutar el instalador.$\nClose Tutti and run the installer again." /SD IDOK
  Abort
FunctionEnd

Function removeElectron
  ReadRegStr $2 HKCU "Software\${OLD}" InstallLocation
  ${If} $2 == ""
    Return
  ${EndIf}
  ${If} ${FileExists} "$2\Uninstall Tutti.exe"
    ; `_?=` hace que se espere a que termine; así no puede borrarse a sí mismo y se quita después.
    ExecWait '"$2\Uninstall Tutti.exe" /S /currentuser _?=$2'
    Delete "$2\Uninstall Tutti.exe"
    RMDir "$2"
    DeleteRegKey HKCU "${OLD_KEY}"
    DeleteRegKey HKCU "Software\${OLD}"
  ${EndIf}
FunctionEnd

Section
  Call waitForApp
  Call removeElectron
  RMDir /r "$INSTDIR\bridge"
  SetOutPath "$INSTDIR"
  File /r "${SOURCE}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Tutti.lnk" "$INSTDIR\tutti.exe" "" "$INSTDIR\tutti.ico"
  CreateShortcut "$DESKTOP\Tutti.lnk" "$INSTDIR\tutti.exe" "" "$INSTDIR\tutti.ico"
  WriteRegStr HKCU "${KEY}" DisplayName "Tutti"
  WriteRegStr HKCU "${KEY}" DisplayVersion "${VERSION}"
  WriteRegStr HKCU "${KEY}" DisplayIcon "$INSTDIR\tutti.ico"
  WriteRegStr HKCU "${KEY}" Publisher "cyansaju"
  WriteRegStr HKCU "${KEY}" UninstallString '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" NoModify 1
  WriteRegDWORD HKCU "${KEY}" NoRepair 1
  !insertmacro tuttiPath add

  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "--force-run" $1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\tutti.exe"'
  ${ElseIfNot} ${Silent}
    Exec '"$INSTDIR\tutti.exe"'
  ${EndIf}
SectionEnd

; Solo lo que puso el instalador.
Section "Uninstall"
  !insertmacro tuttiPath remove
  Delete "$SMPROGRAMS\Tutti.lnk"
  Delete "$DESKTOP\Tutti.lnk"
  RMDir /r "$INSTDIR\bridge"
  RMDir /r "$INSTDIR\bin"
  Delete "$INSTDIR\tutti.exe"
  Delete "$INSTDIR\tutti.ico"
  Delete "$INSTDIR\node.exe"
  Delete "$INSTDIR\node.LICENSE"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
