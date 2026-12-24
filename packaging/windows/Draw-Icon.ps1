# Build all icons from the project artist's original transparent PNG.
# The artwork occupies (141, 87) through (1352, 1299). Keep a narrow
# transparent margin, centre the entire design, and preserve its aspect ratio.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$art = [Drawing.Bitmap]::new("$PSScriptRoot/RA2-AI-Online.png")
function New-EmblemPng([int]$Width, [int]$Height) {
    $bitmap = [Drawing.Bitmap]::new($Width, $Height)
    $g = [Drawing.Graphics]::FromImage($bitmap)
    $buf = [IO.MemoryStream]::new()
    try {
        $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $target = [Drawing.Rectangle]::new((($Width - $Height) / 2), 0, $Height, $Height)
        $g.DrawImage($art, $target, 115, 62, 1264, 1264, [Drawing.GraphicsUnit]::Pixel)
        $bitmap.Save($buf, [Drawing.Imaging.ImageFormat]::Png)
        return ,$buf.ToArray()
    } finally {
        $buf.Dispose()
        $g.Dispose()
        $bitmap.Dispose()
    }
}

$folder = (Resolve-Path "$PSScriptRoot/../../src/app").Path
[IO.File]::WriteAllBytes("$folder/vera_icon.png",(New-EmblemPng 256 256))
[IO.File]::WriteAllBytes("$folder/title_bar_logo.png",(New-EmblemPng 51 22))
[IO.File]::WriteAllBytes("$folder/title_bar_logo@2x.png",(New-EmblemPng 102 44))
$stream = [IO.File]::Create("$PSScriptRoot/ra2ai.ico")
$writer = [IO.BinaryWriter]::new($stream)
$sizes = @(16,24,32,48,64,128,256)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Length)
    $offset = 6 + 16*$sizes.Length
    $images = foreach($size in $sizes) {
        $bytes = New-EmblemPng $size $size
        $writer.Write([byte]($size % 256))
        $writer.Write([byte]($size % 256))
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$bytes.Length)
        $writer.Write([uint32]$offset)
        $offset += $bytes.Length
        ,$bytes
    }
    foreach ($png in $images) {$writer.Write([byte[]]$png)}
} finally { $writer.Dispose() }
$art.Dispose()
