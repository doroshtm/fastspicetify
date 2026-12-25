# sheet.ps1 <out> <names>: puts screenshots side by side, two across, to look at several at once
param([string]$Out, [string[]]$Names)
Add-Type -AssemblyName System.Drawing
$work = if($env:WORK) { $env:WORK } else { "$PSScriptRoot\..\work" }
$shots = (Resolve-Path "$work\shots").Path
$rows = [math]::Ceiling($Names.Count / 2)
$sheet = New-Object System.Drawing.Bitmap 1600, (500 * $rows + 20 * $rows)
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.InterpolationMode = 'HighQualityBicubic'
$g.Clear([System.Drawing.Color]::Gray)
$font = New-Object System.Drawing.Font 'Segoe UI', 11
for($i = 0; $i -lt $Names.Count; ++$i) {
    $x = 800 * ($i % 2)
    $y = 520 * [math]::Floor($i / 2)
    $file = "$shots\$($Names[$i]).png"
    if(Test-Path $file) {
        $image = [System.Drawing.Image]::FromFile($file)
        $g.DrawImage($image, $x, $y + 20, 796, 498)
        $image.Dispose()
    }
    $g.DrawString($Names[$i], $font, [System.Drawing.Brushes]::White, $x + 4, $y)
}
$sheet.Save("$shots\$Out.png")
