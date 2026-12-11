# Windows PowerShell 5.1 smoke tests; no models or network required.
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path $PSScriptRoot -Parent) 'script-logging.ps1')
$root = Join-Path ([IO.Path]::GetTempPath()) ("kinethera-log-tests-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
try {
    Initialize-KinetheraLog 'test' $root
    $shell = (Get-Command powershell.exe).Source
    Invoke-KinetheraProcess -Label 'Exit zero' -FilePath $shell -Arguments @('-NoProfile','-Command','[Console]::WriteLine("stdout"); [Console]::Error.WriteLine("stderr"); exit 0')
    $prefix = Join-Path $script:KinetheraLogDir 'process-001'
    if ((Get-Content "$prefix.stdout.log" -Raw).Trim() -ne 'stdout') { throw 'stdout was not captured' }
    if ((Get-Content "$prefix.stderr.log" -Raw).Trim() -ne 'stderr') { throw 'stderr was not captured' }
    $failed = $false
    try {
        Invoke-KinetheraProcess -Label 'Exit seven' -FilePath $shell -Arguments @('-NoProfile','-Command','exit 7')
    } catch {
        if ($_ -notmatch 'exit 7') { throw }
        $failed = $true
    }
    if (!$failed) { throw 'Nonzero exit was incorrectly accepted' }
    $dest = Join-Path $root 'model with spaces.gguf'
    [IO.File]::WriteAllText("$dest.part",'complete test download')
    $hash = (Get-FileHash -LiteralPath "$dest.part").Hash
    if (!(Restore-KinetheraPartial $dest $hash)) { throw 'Complete partial not recovered' }
    if (!(Test-Path -LiteralPath $dest) -or (Test-Path -LiteralPath "$dest.part")) { throw 'Recovery failed' }
    [IO.File]::WriteAllText("$dest.part",'incomplete')
    if (Restore-KinetheraPartial $dest $hash) { throw 'Invalid partial accepted' }
    if (!(Test-Path -LiteralPath "$dest.part")) { throw 'Incomplete partial was deleted' }
    $line = Format-KinetheraDownload 1048576 524288 '50 2M 50 1M 0 0 512k 0 00:04 00:02 00:02 512k'
    if ($line -notmatch '50%.*ETA 00:02') { throw 'Download formatting failed' }
    Write-KinetheraLog 'All logging smoke tests passed'
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
