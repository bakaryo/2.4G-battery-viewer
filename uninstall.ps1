# Wireless Battery 卸载脚本
# 用法:  powershell -ExecutionPolicy Bypass -File uninstall.ps1 [-KeepSettings]
param([switch]$KeepSettings)
$ErrorActionPreference = 'Continue'
$dst = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'app'
$desk = [Environment]::GetFolderPath('Desktop')
$programs = [Environment]::GetFolderPath('Programs')
$startup = [Environment]::GetFolderPath('Startup')

Write-Host '[1/3] 结束进程 ...'
Get-Process | Where-Object { $_.ProcessName -in @('WirelessBattery') } | Stop-Process -Force -ErrorAction SilentlyContinue
Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'python*' -and $_.CommandLine -like '*my_devices.py*' } |
  ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 500

Write-Host '[2/3] 删除快捷方式与安装目录 ...'
Remove-Item (Join-Path $desk 'Wireless Battery.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $programs 'Wireless Battery.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $startup 'Wireless Battery.lnk') -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath 'HKCU:\Software\Classes\AppUserModelId\WirelessBattery.Desktop' -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $dst -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $env:LOCALAPPDATA 'WirelessBattery') -Recurse -Force -ErrorAction SilentlyContinue

Write-Host '[3/3] 清理设置 ...'
if (-not $KeepSettings) {
  Remove-Item (Join-Path $env:APPDATA 'WirelessBattery') -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host '卸载完成。'