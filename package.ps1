param([string]$Example = 'validation\showcase')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
cargo build --release --locked --offline
if ($LASTEXITCODE) { throw 'Build failed' }
$dest = Join-Path $PSScriptRoot 'dist\Kinethera'
$rt = Join-Path $dest 'runtime'
New-Item -ItemType Directory -Force $rt | Out-Null
Copy-Item -LiteralPath target\release\kinethera.exe -Destination "$dest\Kinethera.exe" -Force
Copy-Item -LiteralPath README.md -Destination $dest -Force
foreach ($pattern in @('*.dll','*.txt','sd-cli.exe','*.gguf','*.safetensors','ljspeech.onnx*')) {
    Get-ChildItem -Path "runtime\$pattern" -File | Copy-Item -Destination $rt -Force
}
foreach ($folder in @('piper','Rhubarb-Lip-Sync-1.14.0-Windows')) {
    Copy-Item -LiteralPath "runtime\$folder" -Destination $rt -Recurse -Force
}
$ffmpeg = (Get-Command ffmpeg.exe).Source
Copy-Item -LiteralPath $ffmpeg -Destination $rt -Force
$license = Join-Path (Split-Path (Split-Path $ffmpeg)) 'LICENSE.txt'
if (Test-Path $license) { Copy-Item -LiteralPath $license -Destination "$rt\ffmpeg-license.txt" -Force }
foreach ($file in @('sd-cli.exe','ggml-cuda.dll','ffmpeg.exe','ljspeech.onnx','ljspeech.onnx.json','wan.gguf','umt5.gguf','vae.safetensors','riffusion.safetensors')) {
    if (!(Test-Path "$rt\$file")) { throw "Missing $file. Run setup.ps1 first." }
}
if (Test-Path "$Example\Example.kine") {
    $sample=Join-Path $dest 'Example'
    New-Item -ItemType Directory -Force $sample | Out-Null
    Copy-Item -LiteralPath "$Example\Example.kine","$Example\Example.mp4","$Example\media" -Destination $sample -Recurse -Force
}
Get-Item "$dest\Kinethera.exe" | Select-Object FullName,Length
