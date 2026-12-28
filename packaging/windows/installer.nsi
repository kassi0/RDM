!include "MUI2.nsh"
!include "x64.nsh"

!define APP_NAME "Remote Access Manager"
!define APP_EXE "remote-access-manager.exe"
!define APP_VERSION "0.2.10"
!define APP_PUBLISHER "Remote Access Manager"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RemoteAccessManager"

!ifndef SOURCE_EXE
  !define SOURCE_EXE "..\..\dist\remote-access-manager.exe"
!endif
!ifndef SOURCE_ICON
  !define SOURCE_ICON "..\assets\remote-access-manager.ico"
!endif
!ifndef SOURCE_README
  !define SOURCE_README "..\..\README.md"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\..\dist\RemoteAccessManager-${APP_VERSION}-Setup.exe"
!endif

Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\${APP_NAME}"
InstallDirRegKey HKLM "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel admin
Unicode True
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "${SOURCE_ICON}"
!define MUI_UNICON "${SOURCE_ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Iniciar ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "PortugueseBR"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Esta aplicação requer Windows 64 bits (x64)."
    Abort
  ${EndIf}
FunctionEnd

Section "Remote Access Manager" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"

  ; Durante auto-update silencioso, aguarda o encerramento do processo anterior
  ${If} ${Silent}
    Sleep 1500
  ${EndIf}

  File "${SOURCE_EXE}"
  File "${SOURCE_ICON}"
  File "${SOURCE_README}"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Atalhos do Menu Iniciar e Área de Trabalho
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\remote-access-manager.ico" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Desinstalar ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\remote-access-manager.ico" 0
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\remote-access-manager.ico" 0

  ; Registro em Adicionar ou Remover Programas
  WriteRegStr HKLM "Software\${APP_NAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegStr HKLM "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\remote-access-manager.ico"
  WriteRegDWORD HKLM "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_REG_KEY}" "NoRepair" 1

  ; Relança automaticamente após auto-update silencioso
  ${If} ${Silent}
    Exec "$INSTDIR\${APP_EXE}"
  ${EndIf}
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\remote-access-manager.ico"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Desinstalar ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  DeleteRegKey HKLM "${UNINSTALL_REG_KEY}"
  DeleteRegKey HKLM "Software\${APP_NAME}"
SectionEnd
