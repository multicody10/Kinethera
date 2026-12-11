param(
    [string]$Package = $(if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'Kinethera.exe')) { $PSScriptRoot } else { Join-Path $PSScriptRoot 'dist\Kinethera' }),
    [string]$Output = (Join-Path $PSScriptRoot 'validation\packaged'),
    [switch]$SkipShowcase
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\script-logging.ps1"
Initialize-KinetheraLog 'verify-package' $PSScriptRoot
try {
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
Write-KinetheraLog "Verifying package at $Package"
foreach ($name in $required) {
    $file = Get-Item -LiteralPath (Join-Path $Package $name) -ErrorAction Stop
    if ($file.PSIsContainer -or $file.Length -eq 0) { throw "Invalid package file: $name" }
    Write-KinetheraLog "Found $name ($(Format-KinetheraSize $file.Length))"
}
$run = Join-Path $Output ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run -Force | Out-Null
function Test-Film([string]$Path) {
    $file = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($file.Length -eq 0) { throw "Empty video: $Path" }
    Invoke-KinetheraProcess -Label "Decoding $Path" -FilePath (Join-Path $runtime 'ffmpeg.exe') -Arguments @('-nostdin','-hide_banner','-loglevel','error','-stats','-xerror','-i',$Path,'-map','0:v:0','-map','0:a:0','-f','null','-')
}
function Test-Mode([string]$Mode, [string]$Name) {
    $dir = Join-Path $run $Name
    New-Item -ItemType Directory -Path $dir | Out-Null
    Invoke-KinetheraProcess -Label "Running $Mode" -FilePath $exe -Arguments @($Mode,$dir) -WorkingDirectory $run -ProgressPath (Join-Path $dir 'progress.log')
    $log = Join-Path $dir 'result.log'
    if (!(Test-Path -LiteralPath $log) -or (Get-Content -LiteralPath $log -Raw).Trim() -ne 'Ok(())') {
        if (Test-Path -LiteralPath $log) { Write-KinetheraLog (Get-Content -LiteralPath $log -Raw) }
        throw "$Mode failed. See $dir"
    }
    Test-Film (Join-Path $dir 'Example.mp4')
    Write-KinetheraLog "$Mode passed"
}
Test-Mode '--verify' 'smoke'
if (!$SkipShowcase) {
    Test-Film (Join-Path $Package 'Example\Example.mp4')
    Test-Mode '--verify-package' 'showcase'
}
Write-KinetheraLog "Package verification passed. Results: $run"
} catch {
    Write-KinetheraLog "FAILED: $_"
    throw
}
