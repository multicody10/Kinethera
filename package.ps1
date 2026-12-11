param([string]$Example = 'validation\showcase', [switch]$Verify, [switch]$Audit, [switch]$SkipBuild, [switch]$ConsumeRuntime, [string]$FFmpegPath)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
. "$PSScriptRoot\script-logging.ps1"
Initialize-KinetheraLog 'package' $PSScriptRoot
function Stage-KinetheraRuntime([string]$Source, [string]$Destination) {
    if ($ConsumeRuntime) {
        Write-KinetheraLog "Moving $Source into disposable package staging"
        Move-Item -LiteralPath $Source -Destination $Destination -ErrorAction Stop
    } elseif (Test-Path -LiteralPath $Source -PathType Container) {
        Copy-KinetheraDirectory $Source $Destination
    } else {
        Copy-KinetheraFile $Source $Destination
    }
}
try {
    if ($SkipBuild) {
        if (!(Test-Path -LiteralPath 'target\release\kinethera.exe' -PathType Leaf)) { throw 'Release executable missing.' }
        Write-KinetheraLog 'Using existing release executable'
    } else {
        Invoke-KinetheraProcess -Label 'Building release executable' -FilePath (Get-Command cargo.exe).Source -Arguments @('build','--release','--locked','--offline')
    }
    $dest = Join-Path $PSScriptRoot 'dist\Kinethera'
    $rt = Join-Path $dest 'runtime'
    if ($ConsumeRuntime -and (Test-Path -LiteralPath $dest)) { throw 'ConsumeRuntime requires a fresh destination.' }
    Write-KinetheraLog "Preparing package directory: $dest"
    New-Item -ItemType Directory -Force $rt | Out-Null
    Copy-KinetheraFile 'target\release\kinethera.exe' "$dest\Kinethera.exe"
    foreach ($name in @('README.md','LICENSE','THIRD_PARTY_NOTICES.md','CHANGELOG.md','setup.ps1','setup-quality.ps1','verify-package.ps1','script-logging.ps1')) {
        Copy-KinetheraFile $name (Join-Path $dest $name)
    }
    Write-KinetheraLog 'Synchronizing inference runtime and model weights'
    foreach ($pattern in @('*.dll','*.txt','sd-cli.exe','*.gguf','*.safetensors','ljspeech.onnx*')) {
        Get-ChildItem -Path "runtime\$pattern" -File | ForEach-Object {
            Stage-KinetheraRuntime $_.FullName (Join-Path $rt $_.Name)
        }
    }
    foreach ($folder in @('piper','Rhubarb-Lip-Sync-1.14.0-Windows')) {
        Stage-KinetheraRuntime "runtime\$folder" (Join-Path $rt $folder)
    }
    foreach ($folder in @('rife','realesrgan')) {
        if (Test-Path -LiteralPath "runtime\$folder") {
            Stage-KinetheraRuntime "runtime\$folder" (Join-Path $rt $folder)
        } else {
            Write-KinetheraLog "Optional runtime not installed: $folder"
        }
    }
    $ffmpeg = if ($FFmpegPath) { (Resolve-Path -LiteralPath $FFmpegPath).Path } else { (Get-Command ffmpeg.exe).Source }
    Copy-KinetheraFile $ffmpeg "$rt\ffmpeg.exe"
    $license = Join-Path (Split-Path (Split-Path $ffmpeg)) 'LICENSE.txt'
    if (Test-Path -LiteralPath $license) { Copy-KinetheraFile $license "$rt\ffmpeg-license.txt" }
    Write-KinetheraLog 'Checking required runtime files'
    foreach ($file in @('sd-cli.exe','ggml-cuda.dll','ffmpeg.exe','ljspeech.onnx','ljspeech.onnx.json','wan.gguf','umt5.gguf','vae.safetensors','riffusion.safetensors')) {
        if (!(Test-Path -LiteralPath "$rt\$file" -PathType Leaf) -or (Get-Item -LiteralPath "$rt\$file").Length -eq 0) {
            throw "Missing or empty $file. Run setup.ps1 first."
        }
        Write-KinetheraLog "Found $file"
    }
    if (Test-Path -LiteralPath "$Example\Example.kine") {
        Write-KinetheraLog 'Bundling showcase film and media'
        foreach ($name in @('Example.mp4','media')) {
            if (!(Test-Path -LiteralPath (Join-Path $Example $name))) { throw "Incomplete showcase: $name" }
        }
        $sample = Join-Path $dest 'Example'
        New-Item -ItemType Directory -Force $sample | Out-Null
        Copy-KinetheraFile "$Example\Example.kine" "$sample\Example.kine"
        Copy-KinetheraFile "$Example\Example.mp4" "$sample\Example.mp4"
        Copy-KinetheraDirectory "$Example\media" "$sample\media"
    } else {
        Write-KinetheraLog 'No local showcase; skipping optional example'
    }
    if ($Verify) {
        if (!(Test-Path -LiteralPath "$Example\Example.kine")) {
            throw 'Showcase missing. Generate it with --showcase before packaging.'
        }
        Write-KinetheraLog 'Starting packaged application verification'
        & "$PSScriptRoot\verify-package.ps1" -Package $dest
    }
    Copy-KinetheraFile 'compliance\REDISTRIBUTION_AUDIT.md' (Join-Path $dest 'REDISTRIBUTION_AUDIT.md')
    if ($Audit) {
        Write-KinetheraLog 'Collecting redistribution audit evidence (not release approval)'
        & "$PSScriptRoot\audit-licenses.ps1" -Package $dest
    }
    Write-KinetheraLog 'LOCAL BUILD ONLY: public redistribution requires artifact-specific license review.'
    Write-KinetheraLog "Packaging complete: $dest\Kinethera.exe ($(Format-KinetheraSize (Get-Item -LiteralPath "$dest\Kinethera.exe").Length))"
} catch {
    Write-KinetheraLog "FAILED: $_"
    throw
}
