# -Out: build to another file name (for example while the launcher is open)
param([string]$Out = '')
# Builds "Cove.exe" one folder up with the C# compiler that ships with Windows (.NET Framework 4).
# Also draws the launcher's logo (a recompile loop around a play button): logo.png next to the exe for the
# window, and launcher.ico (256 to 16 px) for the exe.
$src  = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $src
$csc  = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$ico  = Join-Path $src 'launcher.ico'
Add-Type -AssemblyName System.Drawing

function Round-Rect($r, $rad) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = $rad * 2
    $p.AddArc($r.X, $r.Y, $d, $d, 180, 90)
    $p.AddArc($r.Right - $d, $r.Y, $d, $d, 270, 90)
    $p.AddArc($r.Right - $d, $r.Bottom - $d, $d, $d, 0, 90)
    $p.AddArc($r.X, $r.Bottom - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}
# Cove's logo: a wave rolling into a cove, in a ring, on a tile from sea blue to violet
function Draw-Logo([int]$s) {
    $bmp = New-Object Drawing.Bitmap($s, $s)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $k = $s / 256.0
    # the tile: deep sea blue to violet, a light from above
    $r = New-Object Drawing.RectangleF((8 * $k), (8 * $k), (240 * $k), (240 * $k))
    $tile = Round-Rect $r (58 * $k)
    $bg = New-Object Drawing.Drawing2D.LinearGradientBrush($r, [Drawing.Color]::FromArgb(47, 168, 255), [Drawing.Color]::FromArgb(109, 76, 230), [single]55)
    $g.FillPath($bg, $tile)
    $shine = New-Object Drawing.Drawing2D.LinearGradientBrush($r, [Drawing.Color]::FromArgb(80, 255, 255, 255), [Drawing.Color]::FromArgb(0, 255, 255, 255), [single]90)
    $g.FillPath($shine, $tile)
    # the cove: a circle, and inside it a wave rolling in
    $c = 128 * $k; $rad = 76 * $k
    $circle = New-Object Drawing.Drawing2D.GraphicsPath
    $circle.AddEllipse([single]($c - $rad), [single]($c - $rad), [single](2 * $rad), [single](2 * $rad))
    $g.SetClip($circle)
    # the sea: a wave across the middle, a curl at its crest, filled down to the bottom
    $wave = New-Object Drawing.Drawing2D.GraphicsPath
    $wave.AddBezier([single](40 * $k), [single](166 * $k), [single](80 * $k), [single](134 * $k), [single](104 * $k), [single](122 * $k), [single](132 * $k), [single](128 * $k))
    $wave.AddBezier([single](132 * $k), [single](128 * $k), [single](164 * $k), [single](134 * $k), [single](172 * $k), [single](162 * $k), [single](150 * $k), [single](168 * $k))
    $wave.AddBezier([single](150 * $k), [single](168 * $k), [single](176 * $k), [single](184 * $k), [single](200 * $k), [single](156 * $k), [single](220 * $k), [single](146 * $k))
    $wave.AddLine([single](220 * $k), [single](146 * $k), [single](220 * $k), [single](230 * $k))
    $wave.AddLine([single](220 * $k), [single](230 * $k), [single](40 * $k), [single](230 * $k))
    $wave.CloseFigure()
    $g.FillPath([Drawing.Brushes]::White, $wave)
    # a second, lighter swell behind it
    $swell = New-Object Drawing.Pen([Drawing.Color]::FromArgb(150, 255, 255, 255), [single](9 * $k)); $swell.StartCap = 'Round'; $swell.EndCap = 'Round'
    $g.DrawBezier($swell, [single](70 * $k), [single](114 * $k), [single](96 * $k), [single](100 * $k), [single](124 * $k), [single](100 * $k), [single](150 * $k), [single](110 * $k))
    $g.ResetClip()
    # the ring round it
    $ring = New-Object Drawing.Pen([Drawing.Color]::White, [single](14 * $k))
    $g.DrawEllipse($ring, [single]($c - $rad), [single]($c - $rad), [single](2 * $rad), [single](2 * $rad))
    $g.Dispose()
    $bmp
}

# logo.png for the window and sidebar
$big = Draw-Logo 256
$big.Save((Join-Path $root 'logo.png'), [Drawing.Imaging.ImageFormat]::Png)

# launcher.ico: one PNG image per size (supported since Windows Vista)
$sizes = 256, 64, 48, 32, 16
$images = foreach ($sz in $sizes) {
    $ms = New-Object IO.MemoryStream
    (Draw-Logo $sz).Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    , $ms.ToArray()
}
$fs = [IO.File]::Create($ico)
$w = New-Object IO.BinaryWriter($fs)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write($img) }
$w.Close()

# The launcher itself: a WPF program (src\App), its window layouts embedded in it
$app = Join-Path $src 'App'
$fw  = Split-Path -Parent $csc
$wpf = Join-Path $fw 'WPF'
$refs = @('System.dll', 'System.Core.dll', 'System.Xml.dll', 'System.Xaml.dll', 'System.Drawing.dll', 'System.Windows.Forms.dll',
          'System.Web.Extensions.dll', 'Microsoft.CSharp.dll', 'System.Security.dll', 'Microsoft.VisualBasic.dll',
          (Join-Path $wpf 'WindowsBase.dll'), (Join-Path $wpf 'WindowsFormsIntegration.dll'), (Join-Path $wpf 'PresentationCore.dll'), (Join-Path $wpf 'PresentationFramework.dll')) |
        ForEach-Object { "/r:$_" }
$res = Get-ChildItem $app -Filter *.xaml | ForEach-Object { "/resource:$($_.FullName),$($_.Name)" }
# Windows' own interfaces (Bluetooth pairing, Bluetooth.cs): their descriptions ship with every Windows 10 and 11
# (System32\WinMetadata), so no Windows SDK is needed. Without them (older Windows) the launcher is built without
# Bluetooth pairing and opens Windows' Bluetooth page instead.
$wm = Join-Path $env:WINDIR 'System32\WinMetadata'
$defines = @()
if ((Test-Path (Join-Path $wm 'Windows.Devices.winmd')) -and (Test-Path (Join-Path $wm 'Windows.Foundation.winmd'))) {
    $refs += "/r:$(Join-Path $fw 'System.Runtime.dll')", "/r:$(Join-Path $fw 'System.Runtime.InteropServices.WindowsRuntime.dll')",
             "/r:$(Join-Path $wm 'Windows.Devices.winmd')", "/r:$(Join-Path $wm 'Windows.Foundation.winmd')"
    $defines = @('/define:WINRT')
}
# the browser inside the launcher (Browser.cs): Microsoft's WebView2 (the Edge engine Windows already has), from
# src\lib\webview2; its three files go next to the program
$wv2 = Join-Path $src 'lib\webview2'
$refs += "/r:$(Join-Path $wv2 'Microsoft.Web.WebView2.Core.dll')", "/r:$(Join-Path $wv2 'Microsoft.Web.WebView2.Wpf.dll')"
$outExe = if ($Out) { $Out } else { Join-Path $root 'Cove.exe' }
foreach ($f in 'Microsoft.Web.WebView2.Core.dll', 'Microsoft.Web.WebView2.Wpf.dll', 'WebView2Loader.dll') {
    $to = Join-Path (Split-Path -Parent $outExe) $f
    if (-not (Test-Path $to) -or (Get-Item $to).Length -ne (Get-Item (Join-Path $wv2 $f)).Length) { Copy-Item (Join-Path $wv2 $f) $to -Force }
}
& $csc /nologo /target:winexe /optimize+ /platform:anycpu /codepage:65001 /nowarn:618,649 "/win32icon:$ico" @refs @res @defines `
    "/out:$(if ($Out) { $Out } else { Join-Path $root 'Cove.exe' })" (Get-ChildItem $app -Filter *.cs | ForEach-Object { $_.FullName })
exit $LASTEXITCODE
