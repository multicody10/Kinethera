# Collect evidence, not automatic legal approval. Run from a source checkout.
param(
    [string]$Package = (Join-Path $PSScriptRoot 'dist\Kinethera'),
    [string]$OutputDirectory,
    [switch]$IncludeNotices
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
. "$PSScriptRoot\script-logging.ps1"
Initialize-KinetheraLog 'license-audit' $PSScriptRoot
$out = Join-Path $PSScriptRoot ("validation\license-audit-" + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + "-$PID")
if ($OutputDirectory) { $out = [IO.Path]::GetFullPath($OutputDirectory) }
if (Test-Path -LiteralPath $out) { throw "Audit directory already exists: $out" }
New-Item -ItemType Directory -Path $out -Force | Out-Null
try {
    $packageRoot = (Resolve-Path -LiteralPath $Package).Path.TrimEnd('\','/')
    if (!(Test-Path -LiteralPath (Join-Path $packageRoot 'Kinethera.exe') -PathType Leaf)) {
        throw 'Build the portable package before auditing it.'
    }
    Write-KinetheraLog "Evidence directory: $out"
    Copy-Item -LiteralPath 'Cargo.lock','Cargo.toml','THIRD_PARTY_NOTICES.md','setup.ps1','setup-quality.ps1','package.ps1','compliance\REDISTRIBUTION_AUDIT.md','compliance\UPSTREAM_REVIEW.md' -Destination $out
    $revision = & git rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Cannot establish source revision' }
    $revision | Set-Content -LiteralPath (Join-Path $out 'source-revision.txt')
    & rustc -vV | Set-Content -LiteralPath (Join-Path $out 'rustc-version.txt')
    if ($LASTEXITCODE -ne 0) { throw 'Cannot establish compiler version' }
    Invoke-KinetheraProcess -Label 'Resolve locked Windows x64 dependency graph' -FilePath (Get-Command cargo.exe).Source -Arguments @('metadata','--format-version','1','--locked','--offline','--filter-platform','x86_64-pc-windows-msvc') -QuietOutput
    $prefix = Join-Path $script:KinetheraLogDir ('process-{0:D3}' -f $script:KinetheraCommandIndex)
    $metadataPath = Join-Path $out 'cargo-metadata.json'
    Copy-Item -LiteralPath "$prefix.stdout.log" -Destination $metadataPath
    $metadata = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
    $nodes = @{}
    foreach ($node in $metadata.resolve.nodes) { $nodes[$node.id] = $node }
    $seen = @{}
    $queue = New-Object 'System.Collections.Generic.Queue[string]'
    $queue.Enqueue([string]$metadata.resolve.root)
    while ($queue.Count -gt 0) {
        $id = $queue.Dequeue()
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        if (!$nodes.ContainsKey($id)) { throw "Unresolved dependency: $id" }
        foreach ($dep in $nodes[$id].deps) { $queue.Enqueue([string]$dep.pkg) }
    }
    $crates = @($metadata.packages | Where-Object { $seen.ContainsKey($_.id) -and $_.id -ne $metadata.resolve.root } | Sort-Object name,version)
    $rows = @()
    $missing = @()
    $i = 0
    foreach ($crate in $crates) {
        $i++
        Write-KinetheraLog "Crate $i/$($crates.Count): $($crate.name) $($crate.version)"
        $root = (Split-Path -Parent $crate.manifest_path)
        $dest = Join-Path $out "crate-notices\$($crate.name)-$($crate.version)"
        New-Item -ItemType Directory -Path $dest -Force | Out-Null
        $notices = @(Get-ChildItem -LiteralPath $root -File -Recurse -Force | Where-Object {
            $_.Name -match '^(licen[cs]e|copying|copyright|notice|ofl|unlicense|patents|third[-_ ]party|authors|font[-_ ]license)([._ -]|$)'
        })
        if ($crate.license_file) {
            $explicit = Get-Item -LiteralPath (Join-Path $root $crate.license_file) -ErrorAction Stop
            $notices = @($notices + $explicit | Sort-Object FullName -Unique)
        }
        foreach ($notice in $notices) {
            $relative = $notice.FullName.Substring($root.Length + 1)
            $target = Join-Path $dest $relative
            New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
            Copy-Item -LiteralPath $notice.FullName -Destination $target -Force
        }
        if (!$crate.license -or !$notices.Count) { $missing += "$($crate.name) $($crate.version): missing SPDX metadata or collected notices" }
        $rows += [pscustomobject]@{
            Name=$crate.name; Version=$crate.version; SPDX=$crate.license; LicenseFile=$crate.license_file
            Repository=$crate.repository; Source=$crate.source; NoticeCount=$notices.Count
        }
    }
    $rows | Export-Csv -LiteralPath (Join-Path $out 'windows-crate-licenses.csv') -NoTypeInformation -Encoding UTF8
    if ($IncludeNotices) {
        $licenseRoot = Join-Path $packageRoot 'licenses'
        if (Test-Path -LiteralPath $licenseRoot) { throw 'Notice staging requires a fresh package.' }
        New-Item -ItemType Directory -Path $licenseRoot | Out-Null
        Copy-Item -LiteralPath (Join-Path $out 'crate-notices') -Destination $licenseRoot -Recurse
        Copy-Item -LiteralPath (Join-Path $out 'windows-crate-licenses.csv'),(Join-Path $out 'source-revision.txt'),(Join-Path $out 'UPSTREAM_REVIEW.md') -Destination $licenseRoot
    }
    $artifactRows = @()
    $artifacts = @(Get-ChildItem -LiteralPath $packageRoot -Recurse -File -Force | Sort-Object FullName)
    $index = 0
    foreach ($file in $artifacts) {
        $index++
        $relative = $file.FullName.Substring($packageRoot.Length + 1)
        Write-KinetheraLog "Artifact $index/$($artifacts.Count): $relative"
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        $artifactRows += [pscustomobject]@{
            Path=$relative; Bytes=$file.Length; SHA256=[string]$hash
            FileVersion=$file.VersionInfo.FileVersion; ProductVersion=$file.VersionInfo.ProductVersion
        }
        if (!$relative.StartsWith('licenses\', [StringComparison]::OrdinalIgnoreCase) -and $file.Name -match '^(licen[cs]e|copying|copyright|notice|ofl|unlicense|patents|third[-_ ]party|authors|model_card|ffmpeg-license)([._ -]|$)') {
            $target = Join-Path (Join-Path $out 'package-notices') $relative
            New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination $target -Force
        }
    }
    $artifactRows | Export-Csv -LiteralPath (Join-Path $out 'package-artifacts.csv') -NoTypeInformation -Encoding UTF8
    $ffmpeg = Join-Path $packageRoot 'runtime\ffmpeg.exe'
    foreach ($option in @('-version','-buildconf','-L')) {
        Invoke-KinetheraProcess -Label "Record FFmpeg $option" -FilePath $ffmpeg -Arguments @($option)
        $prefix = Join-Path $script:KinetheraLogDir ('process-{0:D3}' -f $script:KinetheraCommandIndex)
        Copy-Item -LiteralPath "$prefix.stdout.log" -Destination (Join-Path $out "ffmpeg$option.txt")
        Copy-Item -LiteralPath "$prefix.stderr.log" -Destination (Join-Path $out "ffmpeg$option.stderr.txt")
    }
    $ffmpegInfo = (Get-Content -LiteralPath (Join-Path $out 'ffmpeg-buildconf.txt') -Raw) + (Get-Content -LiteralPath (Join-Path $out 'ffmpeg-version.txt') -Raw) + (Get-Content -LiteralPath (Join-Path $out 'ffmpeg-buildconf.stderr.txt') -Raw) + (Get-Content -LiteralPath (Join-Path $out 'ffmpeg-version.stderr.txt') -Raw)
    $blockers = @('Manual review of every resolved crate license expression, embedded assets and notice is required.',
        'Verify corresponding source and distribution rights for exact native executables and libraries.',
        'Verify CUDA component/version eligibility, model license texts and example media rights.',
        'Record reviewer approval tied to the package SHA-256 manifest; this script never grants approval.')
    if ($ffmpegInfo -match '--enable-nonfree') { $blockers += 'FFmpeg has --enable-nonfree: do not redistribute this binary.' }
    if ($ffmpegInfo -match '--enable-gpl') { $blockers += 'FFmpeg is GPL-enabled: collect exact corresponding source, build configuration and license materials.' }
    if ($missing.Count) { $blockers += $missing }
    $blockers | Set-Content -LiteralPath (Join-Path $out 'OPEN-REVIEW.txt') -Encoding UTF8
    Write-KinetheraLog "Collected $($crates.Count) resolved crates and $($artifacts.Count) packaged files. Missing crate evidence: $($missing.Count)."
    Write-KinetheraLog "Distribution status: NOT CLEARED. Review OPEN-REVIEW.txt in $out"
    if ($ffmpegInfo -match '--enable-nonfree') { throw 'Nonfree FFmpeg cannot be redistributed; release blocked.' }
} catch {
    Write-KinetheraLog "FAILED: $_"
    throw
}
