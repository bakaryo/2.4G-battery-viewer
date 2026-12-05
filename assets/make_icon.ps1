# 生成 assets/app.ico（Material 风格：深靛圆角方块 + 白色无线电池图形）
# 用法:  powershell -ExecutionPolicy Bypass -File assets\make_icon.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function RoundedPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
  $p = New-Object System.Drawing.Drawing2D.GraphicsPath
  $d = $r * 2
  $p.AddArc($x, $y, $d, $d, 180, 90)
  $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
  $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
  $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
  $p.CloseFigure()
  return $p
}

function New-IconBitmap([int]$size) {
  $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $g.Clear([System.Drawing.Color]::Transparent)
  $s = [float]$size

  # 深靛渐变底
  $rect = New-Object System.Drawing.RectangleF 0, 0, $s, $s
  $c1 = [System.Drawing.Color]::FromArgb(255, 0x4A, 0x5A, 0x92)
  $c2 = [System.Drawing.Color]::FromArgb(255, 0x28, 0x32, 0x5C)
  $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, $c1, $c2, ([float]90)
  $bgPath = RoundedPath 0 0 $s $s ($s * 0.24)
  $g.FillPath($bg, $bgPath)

  $white = [System.Drawing.Color]::FromArgb(255, 0xF7, 0xF6, 0xFB)
  $soft = [System.Drawing.Color]::FromArgb(160, 0xF7, 0xF6, 0xFB)
  $whiteBrush = New-Object System.Drawing.SolidBrush $white

  # 白色电池（横向）
  $bw = $s * 0.52
  $bh = $s * 0.27
  $bx = ($s - $bw) / 2 - $s * 0.03
  $by = $s * 0.46
  $penW = [float]($s * 0.065)
  $pen = New-Object System.Drawing.Pen $white, $penW
  $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
  $body = RoundedPath $bx $by $bw $bh ($bh * 0.28)
  $g.DrawPath($pen, $body)
  # 正极
  $capW = $s * 0.055
  $capH = $bh * 0.42
  $capPath = RoundedPath ($bx + $bw + $penW * 0.35) ($by + ($bh - $capH) / 2) $capW $capH ($capW * 0.35)
  $g.FillPath($whiteBrush, $capPath)
  # 电量填充
  $inset = $penW * 0.9
  $fillW = ($bw - $inset * 2) * 0.62
  $fillPath = RoundedPath ($bx + $inset) ($by + $inset) $fillW ($bh - $inset * 2) ([float]($s * 0.02))
  $g.FillPath($whiteBrush, $fillPath)

  # 无线弧（电池上方，两道弧 = 无线信号）
  $arcPen = New-Object System.Drawing.Pen $soft, ([float]($s * 0.045))
  $arcPen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
  $arcPen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
  $g.DrawArc($arcPen, ($s * 0.30), ($s * 0.17), ($s * 0.30), ($s * 0.30), 225, 90)
  $g.DrawArc($arcPen, ($s * 0.235), ($s * 0.095), ($s * 0.43), ($s * 0.43), 225, 90)

  $g.Dispose(); $bg.Dispose(); $bgPath.Dispose(); $pen.Dispose()
  $body.Dispose(); $capPath.Dispose(); $fillPath.Dispose()
  $whiteBrush.Dispose(); $arcPen.Dispose()
  return $bmp
}

$frames = @()
foreach ($size in @(16, 24, 32, 48, 64, 128, 256)) {
  $bmp = New-IconBitmap $size
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $frames += ,@{ Size = $size; Bytes = $ms.ToArray() }
  $ms.Dispose(); $bmp.Dispose()
}

$outPath = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) 'app.ico'
$fs = [System.IO.File]::Create($outPath)
$bw = New-Object System.IO.BinaryWriter $fs
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$frames.Count)
$offset = 6 + 16 * $frames.Count
foreach ($f in $frames) {
  $w = if ($f.Size -ge 256) { 0 } else { $f.Size }
  $bw.Write([Byte]$w); $bw.Write([Byte]$w)
  $bw.Write([Byte]0); $bw.Write([Byte]0)
  $bw.Write([UInt16]1); $bw.Write([UInt16]32)
  $bw.Write([UInt32]$f.Bytes.Length); $bw.Write([UInt32]$offset)
  $offset += $f.Bytes.Length
}
foreach ($f in $frames) { $bw.Write($f.Bytes) }
$bw.Flush(); $bw.Dispose(); $fs.Dispose()
Write-Host ("written: {0} ({1:N0} bytes)" -f $outPath, (Get-Item $outPath).Length)
