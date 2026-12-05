; Wireless Battery — NSIS 安装包脚本（per-user，无需管理员）
; 由 tools/build_installer.ps1 调用，产物：dist\installer\WirelessBattery-<version>-win64-setup.exe
Unicode true

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "2.1.0"
!endif
!define PRODUCT_NAME "Wireless Battery"
!define PRODUCT_EXE "WirelessBattery.exe"
!define PRODUCT_PUBLISHER "bakaryo"
!define PRODUCT_URL "https://github.com/bakaryo/2.4G-battery-viewer"
!define UPSTREAM_URL "https://github.com/yszyszysz233/2.4G-battery-viewer"

Name "${PRODUCT_NAME}"
OutFile "..\dist\installer\WirelessBattery-${PRODUCT_VERSION}-win64-setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\WirelessBattery"
InstallDirRegKey HKCU "Software\WirelessBattery" "InstallDir"
SetCompressor /SOLID lzma
SetCompressorDictSize 64
BrandingText "${PRODUCT_NAME} ${PRODUCT_VERSION}"
ShowInstDetails show
ShowUninstDetails show
XPStyle on

VIProductVersion "${PRODUCT_VERSION}.0"
VIAddVersionKey "ProductName" "${PRODUCT_NAME}"
VIAddVersionKey "ProductVersion" "${PRODUCT_VERSION}"
VIAddVersionKey "FileVersion" "${PRODUCT_VERSION}"
VIAddVersionKey "CompanyName" "${PRODUCT_PUBLISHER}"
VIAddVersionKey "FileDescription" "${PRODUCT_NAME} 安装程序"
VIAddVersionKey "LegalCopyright" ""
VIAddVersionKey "Comments" "基于 ${UPSTREAM_URL} 的 Rust 重写"

!define MUI_ICON "..\assets\app.ico"
!define MUI_UNICON "..\assets\app.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "安装 ${PRODUCT_NAME}"
!define MUI_WELCOMEPAGE_TEXT "即将安装 ${PRODUCT_NAME} ${PRODUCT_VERSION}。\r\n\r\nWindows 10/11 无线外设（罗技 GPW2 / Valkyrie VK75）电量小工具：任务栏小窗口 + 单个托盘图标 + 每 2 秒实时电量，电量跌破 20% / 10% 时弹 Windows 通知。\r\n\r\n安装到当前用户目录，不需要管理员权限。"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PRODUCT_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 ${PRODUCT_NAME}"
!define MUI_FINISHPAGE_LINK "上游项目：2.4G-battery-viewer"
!define MUI_FINISHPAGE_LINK_LOCATION "${UPSTREAM_URL}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ; 默认装到 D 盘（存在 D: 时）；用户用 /D= 指定过目录则保持用户选择
  ${If} $INSTDIR == "$LOCALAPPDATA\Programs\WirelessBattery"
    ${If} ${FileExists} "D:\*.*"
      StrCpy $INSTDIR "D:\Programs\WirelessBattery"
    ${EndIf}
  ${EndIf}
  ; 关闭正在运行的旧实例
  nsExec::ExecToLog 'taskkill /f /im ${PRODUCT_EXE}'
FunctionEnd

Section "!主程序（必需）" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  File /r "..\dist\WirelessBattery\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\WirelessBattery" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "DisplayName" "${PRODUCT_NAME} ${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "URLInfoAbout" "${PRODUCT_URL}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery" "NoRepair" 1
SectionEnd

Section "桌面 / 开始菜单快捷方式" SecShortcuts
  nsExec::ExecToLog '"$INSTDIR\runtime\python\python.exe" "$INSTDIR\my_devices.py" --install-shortcuts --exe-path "$INSTDIR\${PRODUCT_EXE}"'
SectionEnd

Section "开机自动启动" SecAutostart
  nsExec::ExecToLog '"$INSTDIR\runtime\python\python.exe" "$INSTDIR\my_devices.py" --autostart on --exe-path "$INSTDIR\${PRODUCT_EXE}"'
SectionEnd

Section "-收尾" SecTail
  ; 如果用户取消勾选自启，确保移除旧启动项
  SectionGetFlags ${SecAutostart} $0
  IntOp $1 $0 & 0x1
  ${If} $1 == 0
    nsExec::ExecToLog '"$INSTDIR\runtime\python\python.exe" "$INSTDIR\my_devices.py" --autostart off --exe-path "$INSTDIR\${PRODUCT_EXE}"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /f /im ${PRODUCT_EXE}'
  Sleep 500
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"
  Delete "$SMSTARTUP\${PRODUCT_NAME}.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\WirelessBattery"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\WirelessBattery.Desktop"
  DeleteRegKey HKCU "Software\WirelessBattery"
  RMDir /r "$APPDATA\WirelessBattery"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir /r "$INSTDIR"
SectionEnd