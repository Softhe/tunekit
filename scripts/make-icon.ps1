<#
.SYNOPSIS
  Draws the TuneKit icon and writes assets/tunekit.ico and assets/tunekit.png.

.DESCRIPTION
  The icon is three mixer sliders in the app's teal accent on a graphite tile.
  Every size is drawn separately (not downscaled) so the small sizes stay sharp:
  at 48 px and below the tile fills the canvas and the sliders get thicker.
  The .ico stores each size as PNG, which Windows Vista and later read.

  Run from the repository root (Windows, PowerShell 7):
    pwsh scripts/make-icon.ps1
#>
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force $assets | Out-Null

function New-Color([string]$hex) { [System.Drawing.ColorTranslator]::FromHtml($hex) }

function New-RoundedRect([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}

# Draws one size and returns it as PNG bytes. Coordinates are in a 256-unit
# design space and scaled to the target size.
function Get-IconPng([int]$size) {
    $small = $size -le 48
    $bmp = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = $size / 256.0
    $g.ScaleTransform($s, $s)

    # Tile
    if ($small) { $tile = @(0, 0, 256, 256, 52) } else { $tile = @(14, 14, 228, 228, 54) }
    $path = New-RoundedRect $tile[0] $tile[1] $tile[2] $tile[3] $tile[4]
    $grad = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        [System.Drawing.PointF]::new(0, $tile[1]),
        [System.Drawing.PointF]::new(0, $tile[1] + $tile[3]),
        (New-Color '#252c36'), (New-Color '#0f1216'))
    $g.FillPath($grad, $path)
    if (-not $small) {
        $edge = [System.Drawing.Pen]::new((New-Color '#343d49'), 3)
        $g.DrawPath($edge, $path)
    }

    # Sliders: x position and knob height of each.
    if ($small) {
        $xs = 64, 128, 192; $top = 46; $bottom = 210; $track = 24; $knob = 30
    } else {
        $xs = 82, 128, 174; $top = 64; $bottom = 192; $track = 14; $knob = 22
    }
    $knobs = 0.62, 0.18, 0.42   # 0 = top, 1 = bottom
    $trackPen = [System.Drawing.Pen]::new((New-Color '#3a4451'), $track)
    $trackPen.StartCap = 'Round'; $trackPen.EndCap = 'Round'
    $levelPen = [System.Drawing.Pen]::new((New-Color '#2a8f82'), $track)
    $levelPen.StartCap = 'Round'; $levelPen.EndCap = 'Round'
    $accent = [System.Drawing.SolidBrush]::new((New-Color '#3ec9b6'))
    $hole = [System.Drawing.SolidBrush]::new((New-Color '#12171c'))

    for ($i = 0; $i -lt 3; $i++) {
        $x = $xs[$i]
        $ky = $top + ($bottom - $top) * $knobs[$i]
        $g.DrawLine($trackPen, $x, $top, $x, $bottom)
        $g.DrawLine($levelPen, $x, $ky, $x, $bottom)
        $g.FillEllipse($accent, $x - $knob, $ky - $knob, 2 * $knob, 2 * $knob)
        if (-not $small) {
            $r = 8
            $g.FillEllipse($hole, $x - $r, $ky - $r, 2 * $r, 2 * $r)
        }
    }

    $g.Dispose()
    $ms = [System.IO.MemoryStream]::new()
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    , $ms.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($sz in $sizes) { , (Get-IconPng $sz) }

# ICONDIR + one ICONDIRENTRY per size, then the PNG data.
$out = [System.IO.MemoryStream]::new()
$w = [System.IO.BinaryWriter]::new($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim)
    $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write([byte[]]$img) }
$w.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $assets 'tunekit.ico'), $out.ToArray())
[System.IO.File]::WriteAllBytes((Join-Path $assets 'tunekit.png'), $images[-1])
"Wrote assets/tunekit.ico ($($sizes -join ', ') px) and assets/tunekit.png"
