# Wireless Battery 安装脚本：复制到项目内 app\ 目录（D 盘）并创建快捷方式
# 用法（PowerShell）:  powershell -ExecutionPolicy Bypass -File install.ps1 [-Autostart]
param([switch]$Autostart)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = "$root\dist\WirelessBattery"
$dst = Join-Path $root 'app'

if (-not (Test-Path "$src\WirelessBattery.exe")) {
  throw "先运行 pack.ps1 生成 dist\WirelessBattery\WirelessBattery.exe"
}

Write-Host "[1/3] 结束正在运行的 WirelessBattery / 旧版电量托盘 ..."
Get-Process | Where-Object { $_.ProcessName -in @('WirelessBattery','WattLink','电量托盘') } | Stop-Process -Force -ErrorAction SilentlyContinue
Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'python*' -and $_.CommandLine -like '*my_devices.py*' } |
  ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 500

Write-Host "[2/3] 复制文件到 $dst ..."
New-Item -ItemType Directory -Force -Path $dst | Out-Null
Copy-Item "$src\*" $dst -Recurse -Force

Write-Host '[3/3] 创建快捷方式 ...'
$py = "$dst\runtime\python\python.exe"
& $py "$dst\my_devices.py" --install-shortcuts --exe-path "$dst\WirelessBattery.exe" | Out-Host
if ($Autostart) {
  & $py "$dst\my_devices.py" --autostart on --exe-path "$dst\WirelessBattery.exe" | Out-Host
}

Write-Host ''
Write-Host '安装完成：'
Write-Host ("  程序目录 : {0}" -f $dst)
Write-Host ("  桌面入口 : {0}" -f (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Wireless Battery.lnk'))
Write-Host '提示：Win11 新托盘图标默认在任务栏 ^ 溢出区，可拖到任务栏常驻。'

# 清理旧的 C 盘安装副本（历史版本装在 %LOCALAPPDATA%）
$legacy = Join-Path $env:LOCALAPPDATA 'WirelessBattery'
if ((Test-Path $legacy) -and ($legacy -ne $dst)) {
  Write-Host ("  清理旧版 : {0}" -f $legacy)
  Remove-Item $legacy -Recurse -Force -ErrorAction SilentlyContinue
}