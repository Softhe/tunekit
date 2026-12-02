<#
.SYNOPSIS
  Draws the TuneKit icon and writes assets/tunekit.ico and assets/tunekit.png.

.DESCRIPTION
  The icon is a processor chip: metal pins around a dark body, faint circuit
  traces, and a glowing teal die in the middle. Every size is drawn separately
  (not downscaled) so the small sizes stay sharp: at 32 px and below the chip
  gets three thicker pins per side and drops the traces, glow and pin-1 dot.
  The .ico stores each size as PNG, which Windows Vista and later read.

  Run from the repository root (Windows, PowerShell 7):
    pwsh scripts/make-icon.ps1
#>
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force $assets | Out-Null

# Die colours (teal).
$dieLight = '#5eead4'
$dieDark = '#0e7490'

function C([string]$hex, [int]$a = 255) {
    [System.Drawing.Color]::FromArgb($a, [System.Drawing.ColorTranslator]::FromHtml($hex))
}
function P([single]$x, [single]$y) { [System.Drawing.PointF]::new($x, $y) }
function Grad($a, $b, $c1, $c2) { [System.Drawing.Drawing2D.LinearGradientBrush]::new($a, $b, $c1, $c2) }
function Solid($c) { [System.Drawing.SolidBrush]::new($c) }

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

# Draws the chip in a 256-unit design space.
function Draw-Chip($g, [bool]$small) {
    if ($small) {
        $pins = 3; $pinW = 30; $pinLen = 34; $span = 132; $bx = 34; $bs = 188; $br = 26; $ds = 100
    } else {
        $pins = 4; $pinW = 16; $pinLen = 30; $span = 132; $bx = 42; $bs = 172; $br = 24; $ds = 92
    }

    # Pins: rounded metal tabs on all four sides, shaded across their width.
    $step = $span / ($pins - 1)
    $start = 128 - $span / 2
    $pinTop = $bx - $pinLen + 10
    for ($i = 0; $i -lt $pins; $i++) {
        $o = $start + $i * $step - $pinW / 2
        foreach ($rect in @(
                @($o, $pinTop, $pinW, $pinLen, 'v'), @($o, (256 - $pinTop - $pinLen), $pinW, $pinLen, 'v'),
                @($pinTop, $o, $pinLen, $pinW, 'h'), @((256 - $pinTop - $pinLen), $o, $pinLen, $pinW, 'h'))) {
            $path = New-RoundedRect $rect[0] $rect[1] $rect[2] $rect[3] ([math]::Min($rect[2], $rect[3]) * 0.3)
            if ($rect[4] -eq 'v') {
                $b = Grad (P $rect[0] 0) (P ($rect[0] + $rect[2]) 0) (C '#d5dbe3') (C '#8b95a3')
            } else {
                $b = Grad (P 0 $rect[1]) (P 0 ($rect[1] + $rect[3])) (C '#d5dbe3') (C '#8b95a3')
            }
            $g.FillPath($b, $path)
        }
    }

    # Body with a soft drop shadow and a lit top edge.
    $g.FillPath((Solid (C '#000000' 70)), (New-RoundedRect ($bx + 2) ($bx + 6) $bs $bs $br))
    $body = New-RoundedRect $bx $bx $bs $bs $br
    $g.FillPath((Grad (P 0 $bx) (P 0 ($bx + $bs)) (C '#3f4755') (C '#181c23')), $body)
    $edge = Grad (P 0 $bx) (P 0 ($bx + $bs)) (C '#ffffff' 80) (C '#ffffff' 15)
    $g.DrawPath([System.Drawing.Pen]::new($edge, 3), $body)

    $d0 = 128 - $ds / 2
    if (-not $small) {
        # Faint circuit traces: straight in from each pin, then angled onto
        # the die's edge.
        $g.SetClip($body)
        $trace = [System.Drawing.Pen]::new((C $dieLight 55), 3)
        $trace.StartCap = 'Round'; $trace.EndCap = 'Round'; $trace.LineJoin = 'Round'
        $e0 = $bx + 4; $e1 = $bx + $bs - 4
        for ($i = 0; $i -lt $pins; $i++) {
            $o = $start + $i * $step
            $t = [math]::Min([math]::Max($o, $d0 + 14), $d0 + $ds - 14)
            $k = [math]::Abs($o - $t)
            $g.DrawLines($trace, [System.Drawing.PointF[]]@((P $o $e0), (P $o ($d0 - $k)), (P $t $d0)))
            $g.DrawLines($trace, [System.Drawing.PointF[]]@((P $o $e1), (P $o ($d0 + $ds + $k)), (P $t ($d0 + $ds))))
            $g.DrawLines($trace, [System.Drawing.PointF[]]@((P $e0 $o), (P ($d0 - $k) $o), (P $d0 $t)))
            $g.DrawLines($trace, [System.Drawing.PointF[]]@((P $e1 $o), (P ($d0 + $ds + $k) $o), (P ($d0 + $ds) $t)))
        }

        # Glow from the die onto the body.
        $glowPath = [System.Drawing.Drawing2D.GraphicsPath]::new()
        $gr = $ds * 0.95
        $glowPath.AddEllipse(128 - $gr, 128 - $gr, 2 * $gr, 2 * $gr)
        $glow = [System.Drawing.Drawing2D.PathGradientBrush]::new($glowPath)
        $glow.CenterColor = C $dieLight 90
        $glow.SurroundColors = @((C $dieLight 0))
        $g.FillPath($glow, $glowPath)
        $g.ResetClip()

        # Pin-1 marker.
        $g.FillEllipse((Solid (C '#ffffff' 110)), $bx + 16, $bx + 16, 12, 12)
    }

    # Die: gradient square with a sheen and a highlight edge.
    $die = New-RoundedRect $d0 $d0 $ds $ds ($ds * 0.16)
    $g.FillPath((Grad (P $d0 $d0) (P ($d0 + $ds) ($d0 + $ds)) (C $dieLight) (C $dieDark)), $die)
    $g.SetClip($die)
    $sheen = [System.Drawing.Drawing2D.GraphicsPath]::new()
    $sheen.AddEllipse($d0 - $ds * 0.5, $d0 - $ds * 0.9, $ds * 1.6, $ds * 1.3)
    $g.FillPath((Solid (C '#ffffff' 38)), $sheen)
    $g.ResetClip()
    $g.DrawPath([System.Drawing.Pen]::new((C '#ffffff' 90), 2.5), $die)
}

# Draws one size and returns it as PNG bytes.
function Get-IconPng([int]$size) {
    $bmp = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.ScaleTransform($size / 256.0, $size / 256.0)
    Draw-Chip $g ($size -le 32)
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
