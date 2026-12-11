param([string]$Destination = (Join-Path $PSScriptRoot 'extracted'))
$ErrorActionPreference = 'Stop'
$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'SHA256.json') -Raw | ConvertFrom-Json
if (Test-Path -LiteralPath $Destination) { throw 'Choose a new extraction destination.' }
$archive = Join-Path $PSScriptRoot $manifest.archive
if (Test-Path -LiteralPath $archive) { throw "Archive already exists: $archive" }
$stream = $null
try {
    $stream = [IO.File]::Open($archive, [IO.FileMode]::CreateNew)
    foreach ($part in $manifest.parts) {
        $path = Join-Path $PSScriptRoot $part.name
        Write-Host "Checking $($part.name)"
        if ((Get-Item -LiteralPath $path).Length -ne $part.bytes -or
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $part.sha256) {
            throw "Invalid archive part: $($part.name)"
        }
        $input = [IO.File]::OpenRead($path)
        try { $input.CopyTo($stream, 4MB) } finally { $input.Dispose() }
    }
    $stream.Dispose()
    $stream = $null
    if ((Get-Item -LiteralPath $archive).Length -ne $manifest.bytes -or
        (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $manifest.sha256) {
        throw 'Combined archive verification failed.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    Write-Host 'Extracting verified portable package'
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, [IO.Path]::GetFullPath($Destination))
    Write-Host "Ready: $(Join-Path $Destination 'Kinethera\Kinethera.exe')"
} finally {
    if ($stream) { $stream.Dispose() }
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive -Force }
}
