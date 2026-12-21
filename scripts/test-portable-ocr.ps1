param([string]$Folder = "$PSScriptRoot\..\target\ScreenLens Portable")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$ocr = (Resolve-Path "$Folder\ocr").Path
$fixtures = [ordered]@{
    eng = 'The quick brown fox jumps over the lazy dog'
    deu = 'Fünf schöne Häuser stehen an der Straße'
    pol = 'Zażółć gęślą jaźń'
    ukr = 'Українська мова і література'
}
foreach ($lang in $fixtures.Keys) {
    $bmp = [Drawing.Bitmap]::new(1550,110)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $font = [Drawing.Font]::new('Arial',32)
    $png = [IO.MemoryStream]::new()
    $start = [Diagnostics.ProcessStartInfo]::new("$ocr\tesseract.exe","stdin stdout --tessdata-dir tessdata -l $lang --psm 6 tsv")
    $start.WorkingDirectory = $ocr
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.Environment['PATH'] = "$env:SystemRoot\System32"
    [void]$start.Environment.Remove('TESSDATA_PREFIX')
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $p = $null
    try {
        $g.Clear([Drawing.Color]::White)
        $g.DrawString($fixtures[$lang],$font,[Drawing.Brushes]::Black,20,20)
        $bmp.Save($png,[Drawing.Imaging.ImageFormat]::Png)
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($start)
        $read = $p.StandardOutput.ReadToEndAsync()
        $png.WriteTo($p.StandardInput.BaseStream)
        $p.StandardInput.Close()
        if (!$p.WaitForExit(30000) -or $p.ExitCode -ne 0) { throw "OCR failed for $lang" }
        $timer.Stop()
        $words = $read.Result | ConvertFrom-Csv -Delimiter ([char]9) | Where-Object level -eq '5'
        $actual = ($words.text -join ' ').Trim()
        if ($actual -cne $fixtures[$lang]) { throw "Synthetic $lang mismatch: $actual" }
        "$lang PASS $($timer.ElapsedMilliseconds) ms"
    } finally {
        if ($p) { if (!$p.HasExited) { $p.Kill($true) }; $p.Dispose() }
        $png.Dispose(); $font.Dispose(); $g.Dispose(); $bmp.Dispose()
    }
}
