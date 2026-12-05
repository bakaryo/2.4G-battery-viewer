# 生成 Release 资产：便携 zip + 安装包 + SHA256SUMS
# 用法：powershell -ExecutionPolicy Bypass -File release.ps1 [-Version 2.1.0] [-NoPack]
param(
  [string]$Version = "",
  [switch]$NoPack
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$dist = Join-Path $root 'dist\WirelessBattery'
$outDir = Join-Path $root 'dist\release'

if (-not $Version) {
  $m = Select-String -Path (Join-Path $root 'tray-app\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
  if ($m) { $Version = $m.Matches[0].Groups[1].Value } else { $Version = '2.1.0' }
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

if (-not $NoPack) {
  Write-Host '[1/4] pack.ps1 ...'
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'pack.ps1')
  if ($LASTEXITCODE -ne 0) { throw 'pack.ps1 失败' }
}
if (-not (Test-Path (Join-Path $dist 'WirelessBattery.exe'))) { throw '缺少 dist\WirelessBattery，请先 pack.ps1' }

Write-Host '[2/4] 便携 zip ...'
$portableZip = Join-Path $outDir ('WirelessBattery-' + $Version + '-win64.zip')
if (Test-Path $portableZip) { Remove-Item $portableZip -Force }
Compress-Archive -Path (Join-Path $dist '*') -DestinationPath $portableZip -CompressionLevel Optimal

Write-Host '[3/4] NSIS 安装包 ...'
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\build_installer.ps1') -Version $Version -NoPack
if ($LASTEXITCODE -ne 0) { throw 'build_installer.ps1 失败' }
$setup = Join-Path (Join-Path $root 'dist\installer') ('WirelessBattery-' + $Version + '-win64-setup.exe')
$setupOut = Join-Path $outDir ('WirelessBattery-' + $Version + '-win64-setup.exe')
Copy-Item $setup $setupOut -Force

Write-Host '[4/4] SHA256SUMS ...'
$lines = @()
foreach ($f in @($portableZip, $setupOut)) {
  $hash = (Get-FileHash $f -Algorithm SHA256).Hash.ToLower()
  $lines += ($hash + '  ' + (Split-Path $f -Leaf))
}
[System.IO.File]::WriteAllLines((Join-Path $outDir 'SHA256SUMS'), $lines, (New-Object System.Text.UTF8Encoding($false)))

Write-Host ''
Write-Host 'Release 资产：'
Get-ChildItem $outDir | ForEach-Object { '  {0,-52} {1,8:N2} MB' -f $_.Name, ($_.Length / 1MB) }
