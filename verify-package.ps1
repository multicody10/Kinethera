param(
    [string]$Package = $(if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'Kinethera.exe')) { $PSScriptRoot } else { Join-Path $PSScriptRoot 'dist\Kinethera' }),
    [string]$Output = (Join-Path $PSScriptRoot 'validation\packaged'),
    [switch]$SkipShowcase
)
$ErrorActionPreference = 'Stop'
$Package = (Resolve-Path -LiteralPath $Package).Path
$Output = [IO.Path]::GetFullPath($Output)
$exe = Join-Path $Package 'Kinethera.exe'
$runtime = Join-Path $Package 'runtime'
$required = @(
    'Kinethera.exe',
    'runtime\sd-cli.exe', 'runtime\ggml-cuda.dll', 'runtime\ffmpeg.exe',
    'runtime\wan.gguf', 'runtime\umt5.gguf', 'runtime\vae.safetensors',
    'runtime\riffusion.safetensors', 'runtime\ljspeech.onnx',
    'runtime\ljspeech.onnx.json', 'runtime\piper\piper.exe',
    'runtime\Rhubarb-Lip-Sync-1.14.0-Windows\rhubarb.exe'
)
if (!$SkipShowcase) { $required += @('Example\Example.kine', 'Example\Example.mp4') }
foreach ($name in $required) {
    $file = Get-Item -LiteralPath (Join-Path $Package $name) -ErrorAction Stop
    if ($file.PSIsContainer -or $file.Length -eq 0) { throw "Invalid package file: $name" }
}
$run = Join-Path $Output ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run -Force | Out-Null
function Test-Film([string]$Path) {
    $file = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($file.Length -eq 0) { throw "Empty video: $Path" }
    & (Join-Path $runtime 'ffmpeg.exe') -nostdin -hide_banner -loglevel error -xerror -i $Path -map '0:v:0' -map '0:a:0' -f null -
    if ($LASTEXITCODE -ne 0) { throw "Video decode failed: $Path" }
}
function Test-Mode([string]$Mode, [string]$Name) {
    $dir = Join-Path $run $Name
    New-Item -ItemType Directory -Path $dir | Out-Null
    $process = Start-Process -FilePath $exe -ArgumentList @($Mode, ('"' + $dir + '"')) -WorkingDirectory $run -Wait -PassThru
    $log = Join-Path $dir 'result.log'
    if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $log) -or (Get-Content -LiteralPath $log -Raw).Trim() -ne 'Ok(())') {
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log }
        throw "$Mode failed (exit $($process.ExitCode)). See $dir"
    }
    Test-Film (Join-Path $dir 'Example.mp4')
    Write-Host "$Mode passed"
}
Test-Mode '--verify' 'smoke'
if (!$SkipShowcase) {
    Test-Film (Join-Path $Package 'Example\Example.mp4')
    Test-Mode '--verify-package' 'showcase'
}
Write-Host "Package verification passed. Results: $run"
