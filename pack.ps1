# Wireless Battery 打包脚本：编译 Rust 主程序、整理便携目录 dist\WirelessBattery
# 用法（PowerShell）:  powershell -ExecutionPolicy Bypass -File pack.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

Write-Host '[1/4] 编译 Rust 主程序 ...'
Push-Location "$root\tray-app"
& cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build 失败' }
Pop-Location

Write-Host '[2/4] 准备 Python 运行时 ...'
$runtime = "$root\runtime\python"
if (-not (Test-Path "$runtime\python.exe")) {
  if (Test-Path "$root\build\python-embed\python.exe") {
    New-Item -ItemType Directory -Force -Path "$root\runtime" | Out-Null
    Copy-Item "$root\build\python-embed" "$root\runtime\python" -Recurse -Force
  } else {
    throw "缺少 Python 运行时：$runtime（或 build\python-embed）"
  }
}

Write-Host '[3/4] 组装 dist\WirelessBattery ...'
$dist = "$root\dist\WirelessBattery"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Force -Path "$dist\assets", "$dist\runtime" | Out-Null
Copy-Item "$root\tray-app\target\release\wireless-battery.exe" "$dist\WirelessBattery.exe" -Force
Copy-Item "$root\assets\app.ico" "$dist\assets\app.ico" -Force
Write-Host '[3b/4] 写入图标 / manifest / 版本信息 ...'
& "$root\runtime\python\python.exe" "$root\tools\embed_resources.py" "$dist\WirelessBattery.exe" "$root\assets\app.ico" "$root\tray-app\assets\app.manifest" --version 2.1.0 --product "Wireless Battery" --description "Wireless Battery · 无线外设电量"
if ($LASTEXITCODE -ne 0) { throw '写入 exe 资源失败' }
foreach ($f in @('my_devices.py','protocols.py','hid_core.py','win32_lnk.py','win32_autostart.py','win32_links.py')) {
  Copy-Item "$root\$f" "$dist\$f" -Force
}
Copy-Item "$runtime" "$dist\runtime\python" -Recurse -Force
if (Test-Path "$root\NOTICE") { Copy-Item "$root\NOTICE" "$dist\NOTICE" -Force }

Write-Host '[4/4] 完成'
$exe = Get-Item "$dist\WirelessBattery.exe"
Write-Host ("  EXE : {0}  ({1:N0} KB)" -f $exe.FullName, ($exe.Length / 1KB))
Write-Host ("  目录: dist\WirelessBattery")
Write-Host '下一步：powershell -ExecutionPolicy Bypass -File install.ps1'