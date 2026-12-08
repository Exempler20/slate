Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $root "assets"
New-Item -ItemType Directory -Force -Path $assets | Out-Null

# Mark geometry is shared with the app (src/widgets.rs, s_mark).
# Normalized S path: same points, same stroke ratio, centered on a square canvas.
$S = 1024
$bmp = New-Object System.Drawing.Bitmap($S, $S, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::Transparent)

$scale = 1.20
$cx = 0.57
$cy = 0.45
function Map([double]$x, [double]$y) {
  $px = (($x - $cx) * $scale + 0.5) * $S
  $py = (($y - $cy) * $scale + 0.5) * $S
  return New-Object System.Drawing.PointF([float]$px, [float]$py)
}

$pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::White), ([float]($S * 0.15 * $scale))
$pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Miter
$pen.MiterLimit = 10
$pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Flat
$pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Flat
$pts = @(
  (Map 0.80 0.27),
  (Map 0.52 0.27),
  (Map 0.34 0.45),
  (Map 0.80 0.45),
  (Map 0.62 0.63),
  (Map 0.34 0.63)
)
$g.DrawLines($pen, $pts)
$g.Dispose()
$pen.Dispose()

function Save-Png([System.Drawing.Bitmap]$src, [int]$size) {
  $b = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $gr = [System.Drawing.Graphics]::FromImage($b)
  $gr.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $gr.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
  $gr.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
  $gr.Clear([System.Drawing.Color]::Transparent)
  $gr.DrawImage($src, 0, 0, $size, $size)
  $gr.Dispose()
  $ms = New-Object System.IO.MemoryStream
  $b.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $b.Dispose()
  return $ms.ToArray()
}

$sizes = @(256, 128, 64, 48, 32, 16)
$imgs = New-Object System.Collections.ArrayList
foreach ($s in $sizes) {
  [byte[]]$one = Save-Png $bmp $s
  [void]$imgs.Add($one)
  Write-Output ("size {0} -> {1} bytes" -f $s, $one.Length)
}

[byte[]]$big = Save-Png $bmp 1024
[System.IO.File]::WriteAllBytes((Join-Path $assets "icon.png"), $big)
[System.IO.File]::WriteAllBytes((Join-Path $assets "icon256.png"), (Save-Png $bmp 256))

# Raw RGBA used by the in-app header mark so it renders exactly like the icon.
$rgba = New-Object System.Collections.Generic.List[byte]
$i64 = [System.Drawing.Image]::FromStream((New-Object System.IO.MemoryStream(,[byte[]]$imgs[2])))
for ($y = 0; $y -lt 64; $y++) {
  for ($x = 0; $x -lt 64; $x++) {
    $c = $i64.GetPixel($x, $y)
    $rgba.Add($c.R); $rgba.Add($c.G); $rgba.Add($c.B); $rgba.Add($c.A)
  }
}
$i64.Dispose()
[System.IO.File]::WriteAllBytes((Join-Path $assets "icon64.rgba"), $rgba.ToArray())

$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($ms)
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$imgs.Count)
$offset = 6 + 16 * $imgs.Count
for ($i = 0; $i -lt $imgs.Count; $i++) {
  $s = $sizes[$i]
  [byte[]]$payload = $imgs[$i]
  $dim = if ($s -ge 256) { 0 } else { $s }
  $bw.Write([byte]$dim)
  $bw.Write([byte]$dim)
  $bw.Write([byte]0); $bw.Write([byte]0)
  $bw.Write([uint16]1); $bw.Write([uint16]32)
  $bw.Write([uint32]$payload.Length)
  $bw.Write([uint32]$offset)
  $offset += $payload.Length
}
foreach ($p in $imgs) {
  [byte[]]$payload = $p
  $bw.Write($payload, 0, $payload.Length)
}
$bw.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $assets "icon.ico"), $ms.ToArray())
$bw.Dispose(); $ms.Dispose()
$bmp.Dispose()

Get-ChildItem $assets | Select-Object Name, Length | Format-Table -AutoSize
