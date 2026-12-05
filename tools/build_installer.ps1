# 构建 Wireless Battery 的 Windows 安装包（NSIS，per-user，无需管理员）
# 用法：powershell -ExecutionPolicy Bypass -File tools\build_installer.ps1 [-Version 2.1.0] [-NoPack]
param(
  [string]$Version = "",
  [switch]$NoPack
)
$ErrorActionPreference = 'Stop'
$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $toolsDir
$dist = Join-Path $root 'dist\WirelessBattery'
$outDir = Join-Path $root 'dist\installer'
$nsi = Join-Path $root 'installer\wireless-battery.nsi'

if (-not $Version) {
  $m = Select-String -Path (Join-Path $root 'tray-app\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
  if ($m) { $Version = $m.Matches[0].Groups[1].Value } else { $Version = '2.1.0' }
}

if (-not $NoPack) {
  Write-Host "[1/3] pack.ps1 ..."
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'pack.ps1')
  if ($LASTEXITCODE -ne 0) { throw 'pack.ps1 失败' }
}
if (-not (Test-Path (Join-Path $dist 'WirelessBattery.exe'))) {
  throw '缺少 dist\WirelessBattery\WirelessBattery.exe，请先运行 pack.ps1'
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

function Resolve-Makensis {
  $candidates = @(
    $env:NSIS_MAKENSIS,
    'D:\tools\nsis\makensis.exe',
    (Join-Path $env:ProgramFiles 'NSIS\makensis.exe'),
    (Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'NSIS\makensis.exe')
  )
  foreach ($c in $candidates) {
    if ($c -and (Test-Path $c)) { return $c }
  }
  return $null
}

$makensis = Resolve-Makensis
if (-not $makensis) {
  Write-Host '[2/3] 未找到 makensis，下载便携版 NSIS ...'
  $zip = Join-Path $env:TEMP 'nsis-build.7z'
  $url = 'https://github.com/electron-userland/electron-builder-binaries/releases/download/nsis-3.0.4.2/nsis-3.0.4.2.7z'
  curl.exe -L --retry 3 --max-time 300 -o $zip $url
  if (-not (Test-Path $zip)) { throw 'NSIS 下载失败' }
  $nsisDir = 'D:\tools\nsis'
  New-Item -ItemType Directory -Force -Path $nsisDir | Out-Null
  $sevenZip = Get-Command 7z.exe -ErrorAction SilentlyContinue
  if ($sevenZip) {
    & $sevenZip.Source x -y ('-o' + $nsisDir) $zip | Out-Null
  } elseif (Test-Path 'D:\Bandizip\bc.exe') {
    & 'D:\Bandizip\bc.exe' x -y ('-o:' + $nsisDir) $zip | Out-Null
  } else {
    throw '需要 7z.exe 或 Bandizip 来解压 NSIS 便携包（CI 上 runner 自带 7z）'
  }
  $makensis = Join-Path $nsisDir 'makensis.exe'
}
if (-not (Test-Path $makensis)) { throw ('makensis 不可用: ' + $makensis) }

# 确保 .nsi 为 UTF-8 BOM（NSIS Unicode 版依赖 BOM 识别中文）
$nsiText = [System.IO.File]::ReadAllText($nsi, [System.Text.Encoding]::UTF8)
[System.IO.File]::WriteAllText($nsi, $nsiText, (New-Object System.Text.UTF8Encoding($true)))

Write-Host ("[3/3] 编译安装包 (makensis {0}, version {1}) ..." -f $makensis, $Version)
& $makensis /V3 ("/DPRODUCT_VERSION=" + $Version) $nsi
if ($LASTEXITCODE -ne 0) { throw 'makensis 失败' }

$setup = Join-Path $outDir ("WirelessBattery-" + $Version + "-win64-setup.exe")
if (-not (Test-Path $setup)) { throw '安装包未生成' }
$size = [math]::Round((Get-Item $setup).Length / 1MB, 2)
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash
Write-Host ''
Write-Host '安装包完成：'
Write-Host ("  路径 : " + $setup)
Write-Host ("  大小 : " + $size + " MB")
Write-Host ("  SHA256 : " + $hash)