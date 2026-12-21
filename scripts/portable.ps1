# Run in Windows x64 PowerShell 7 after the locked Tauri release build.
param([string]$OcrRoot = "$env:ProgramFiles\Tesseract-OCR")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$exe = Join-Path $root 'src-tauri\target\release\screenlens.exe'
$output = Join-Path $root 'target\ScreenLens Portable'
$archive = Join-Path $root 'target\ScreenLens-windows-x64.zip'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Build the release first.' }
if (Test-Path -LiteralPath $output) { throw "Move the existing folder before rebuilding: $output" }
if (Test-Path -LiteralPath $archive) { throw "Move the existing ZIP before rebuilding: $archive" }

# Never copy an entire developer installation or existing data directory.
foreach ($line in Get-Content "$PSScriptRoot\ocr.sha256") {
    $hash, $length, $name = $line -split ' '
    $source = Join-Path $OcrRoot $name
    $dest = Join-Path "$output\ocr" $name
    [void][IO.Directory]::CreateDirectory((Split-Path $dest))
    if (!(Test-Path -LiteralPath $source) -and $name -match '^tessdata/(eng|deu|pol|ukr)\.traineddata$') {
        # Explicit build-time acquisition only. Never write into Program Files.
        Invoke-WebRequest "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0/$($Matches[1]).traineddata" -OutFile $dest
    } else {
        Copy-Item -LiteralPath $source -Destination $dest
    }
    if ((Get-Item $dest).Length -ne [long]$length -or (Get-FileHash $dest).Hash -ne $hash) {
        throw "Unexpected OCR input: $name. Do not use this staging folder."
    }
}
Copy-Item -LiteralPath $exe -Destination $output
Copy-Item "$PSScriptRoot\ocr.sha256" $output
[void][IO.Directory]::CreateDirectory("$output\licenses")
Copy-Item "$root\docs\ocr-licenses\*.txt" "$output\licenses"
node "$PSScriptRoot\notices.mjs" "$output\licenses\dependencies.txt"
if ($LASTEXITCODE) { throw 'Dependency notice collection failed.' }
$files = Get-ChildItem $output -Recurse -File | Sort-Object FullName
$files | ForEach-Object {
    "$((Get-FileHash $_.FullName).Hash)  $([IO.Path]::GetRelativePath($output,$_.FullName))"
} | Set-Content "$output\SHA256SUMS.txt" -Encoding utf8NoBOM
[IO.Compression.ZipFile]::CreateFromDirectory($output,$archive,[IO.Compression.CompressionLevel]::Optimal,$true)
Get-FileHash "$output\screenlens.exe","$output\SHA256SUMS.txt",$archive | Format-List Path,Hash
