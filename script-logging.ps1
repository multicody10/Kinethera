# Shared Windows PowerShell 5.1 compatible logging helpers.
function Initialize-KinetheraLog([string]$Name, [string]$Root) {
    $script:KinetheraLogDir = Join-Path $Root ("logs\" + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + "-$Name-$PID")
    New-Item -ItemType Directory -Force -Path $script:KinetheraLogDir | Out-Null
    $script:KinetheraLogFile = Join-Path $script:KinetheraLogDir 'activity.log'
    $script:KinetheraCommandIndex = 0
    Write-KinetheraLog "Starting $Name. Logs: $script:KinetheraLogDir"
}
function Write-KinetheraLog([string]$Message) {
    $line = '[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $Message
    Write-Host $line
    Add-Content -LiteralPath $script:KinetheraLogFile -Value $line -Encoding UTF8
}
function Format-KinetheraSize([long]$Bytes) {
    if ($Bytes -ge 1GB) { return ('{0:N2} GiB' -f ($Bytes / 1GB)) }
    if ($Bytes -ge 1MB) { return ('{0:N1} MiB' -f ($Bytes / 1MB)) }
    return ('{0:N0} bytes' -f $Bytes)
}
function Format-KinetheraTime([double]$Seconds) {
    $time = [TimeSpan]::FromSeconds([Math]::Max(0, $Seconds))
    return '{0:00}:{1:00}:{2:00}' -f [Math]::Floor($time.TotalHours), $time.Minutes, $time.Seconds
}
function Quote-KinetheraArgument([string]$Value) {
    # Windows CreateProcess argument escaping, including quotes and trailing slashes.
    if ($Value.Length -gt 0 -and $Value -notmatch '[\s"]') { return $Value }
    return '"' + (($Value -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"'
}
function Format-KinetheraProgress([string]$Line) {
    if ($Line.StartsWith('progress:')) {
        try {
            $progress = $Line.Substring(9) | ConvertFrom-Json -ErrorAction Stop
            if ($progress.total -gt 0) {
                $percent = 100.0 * $progress.done / $progress.total
                $eta = if ($progress.done -gt 0 -and $progress.seconds_per_unit -gt 0) {
                    Format-KinetheraTime (($progress.total - $progress.done) * $progress.seconds_per_unit)
                } else { 'estimating' }
                return '{0}: {1:N1}% ({2}/{3} {4}), stage ETA {5}' -f $progress.stage, $percent,
                    $progress.done, $progress.total, $progress.unit, $eta
            }
        } catch { }
    }
    return $Line
}
function Invoke-KinetheraProcess {
    param([string]$Label, [string]$FilePath, [string[]]$Arguments = @(),
          [string]$WorkingDirectory = (Get-Location).Path,
          [string]$ProgressPath, [string]$DownloadPath)
    $script:KinetheraCommandIndex++
    $prefix = Join-Path $script:KinetheraLogDir ('process-{0:D3}' -f $script:KinetheraCommandIndex)
    $stdout = "$prefix.stdout.log"
    $stderr = "$prefix.stderr.log"
    $commandLine = ($Arguments | ForEach-Object { Quote-KinetheraArgument $_ }) -join ' '
    Write-KinetheraLog "$Label (starting $FilePath; output: $prefix.*.log)"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $options = @{ FilePath = $FilePath; WorkingDirectory = $WorkingDirectory; PassThru = $true;
        NoNewWindow = $true; RedirectStandardOutput = $stdout; RedirectStandardError = $stderr }
    if ($Arguments.Count -gt 0) { $options.ArgumentList = $commandLine }
    $process = Start-Process @options
    $last = ''
    $lastDownload = 0L
    if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
        $lastDownload = (Get-Item -LiteralPath $DownloadPath).Length
    }
    try {
        while (!$process.WaitForExit(1000)) {
            if ($timer.Elapsed.TotalSeconds -lt 5) { continue }
            $details = @()
            foreach ($path in @($stdout, $stderr, $ProgressPath)) {
                if ($path -and (Test-Path -LiteralPath $path)) {
                    $tail = @(Get-Content -LiteralPath $path -Tail 3 -ErrorAction SilentlyContinue)
                    if ($tail.Count) { $details += @($tail | ForEach-Object { Format-KinetheraProgress $_ }) }
                }
            }
            $summary = ($details | ForEach-Object { $_.ToString().Trim() } | Where-Object { $_ }) -join ' | '
            if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
                $length = (Get-Item -LiteralPath $DownloadPath).Length
                $delta = [Math]::Max(0, $length - $lastDownload)
                $summary = "$summary | Downloaded $(Format-KinetheraSize $length), +$(Format-KinetheraSize $delta)"
                $lastDownload = $length
            }
            if ($summary.Length -gt 600) { $summary = $summary.Substring($summary.Length - 600) }
            if ($summary -and $summary -ne $last) { Write-KinetheraLog $summary; $last = $summary }
            Write-KinetheraLog "$Label still running ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds) elapsed)"
            # The native process remains active during the heartbeat interval.
            if ($process.WaitForExit(4000)) { break }
        }
        $process.WaitForExit()
        $process.Refresh()
        foreach ($path in @($stdout, $stderr)) {
            if (Test-Path -LiteralPath $path) {
                Get-Content -LiteralPath $path -Tail 8 -ErrorAction SilentlyContinue | ForEach-Object {
                    if ($_.Trim()) { Write-KinetheraLog $_.Trim() }
                }
            }
        }
        if ($process.ExitCode -ne 0) { throw "$Label failed (exit $($process.ExitCode)). See $prefix.*.log" }
        Write-KinetheraLog "$Label completed ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds))"
    } finally {
        if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
        $process.Dispose()
    }
}
function Invoke-KinetheraJob([string]$Label, [scriptblock]$Action, [object[]]$Arguments) {
    Write-KinetheraLog "$Label (starting)"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $job = Start-Job -ScriptBlock $Action -ArgumentList $Arguments
    try {
        while (!(Wait-Job -Job $job -Timeout 5)) {
            Write-KinetheraLog "$Label still running ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds) elapsed)"
        }
        $result = Receive-Job -Job $job -ErrorAction Stop
        if ($job.State -ne 'Completed') { throw "$Label failed ($($job.State))" }
        Write-KinetheraLog "$Label completed ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds))"
        return $result
    } finally {
        if ($job.State -eq 'Running') { Stop-Job -Job $job }
        Remove-Job -Job $job -Force -ErrorAction SilentlyContinue
    }
}
function Test-KinetheraHash([string]$Path, [string]$Expected) {
    $actual = Invoke-KinetheraJob "Verifying SHA-256 of $([IO.Path]::GetFileName($Path))" {
        param($File)
        $ErrorActionPreference = 'Stop'
        (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash
    } @($Path)
    if ($actual -ne $Expected) { throw "Invalid checksum for $Path" }
}
function Expand-KinetheraArchive([string]$Path, [string]$Destination) {
    Invoke-KinetheraJob "Extracting $([IO.Path]::GetFileName($Path))" {
        param($File, $Target)
        $ErrorActionPreference = 'Stop'
        Expand-Archive -LiteralPath $File -DestinationPath $Target -Force
    } @($Path, $Destination) | Out-Null
}
function Copy-KinetheraFile([string]$Source, [string]$Destination) {
    $sourceFile = Get-Item -LiteralPath $Source -ErrorAction Stop
    $target = [IO.Path]::GetFullPath($Destination)
    if (Test-Path -LiteralPath $target -PathType Leaf) {
        $existing = Get-Item -LiteralPath $target
        if ($existing.Length -eq $sourceFile.Length -and $existing.LastWriteTimeUtc -eq $sourceFile.LastWriteTimeUtc) {
            Write-KinetheraLog "Unchanged: $($sourceFile.Name)"
            return
        }
    }
    New-Item -ItemType Directory -Force -Path ([IO.Path]::GetDirectoryName($target)) | Out-Null
    Write-KinetheraLog "Copying $($sourceFile.Name) ($(Format-KinetheraSize $sourceFile.Length))"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $part = "$target.part"
    $inputStream = $null
    $outputStream = $null
    $copied = 0L
    $lastReport = 0.0
    try {
        $inputStream = [IO.File]::OpenRead($sourceFile.FullName)
        $outputStream = [IO.File]::Create($part)
        $buffer = New-Object byte[] (4MB)
        while (($count = $inputStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
            $outputStream.Write($buffer, 0, $count)
            $copied += $count
            $elapsed = $timer.Elapsed.TotalSeconds
            if ($elapsed - $lastReport -ge 3) {
                $rate = $copied / [Math]::Max(0.001, $elapsed)
                $remaining = ($sourceFile.Length - $copied) / [Math]::Max(1, $rate)
                $percent = 100.0 * $copied / [Math]::Max(1, $sourceFile.Length)
                Write-KinetheraLog ('{0}: {1:N1}% ({2}/{3}), {4}/s, ETA {5}' -f $sourceFile.Name, $percent,
                    (Format-KinetheraSize $copied), (Format-KinetheraSize $sourceFile.Length),
                    (Format-KinetheraSize ([long]$rate)), (Format-KinetheraTime $remaining))
                $lastReport = $elapsed
            }
        }
        $outputStream.Dispose()
        $outputStream = $null
        $inputStream.Dispose()
        $inputStream = $null
        if ($copied -ne $sourceFile.Length) { throw "File changed while copying: $Source" }
        Move-Item -LiteralPath $part -Destination $target -Force
        [IO.File]::SetLastWriteTimeUtc($target, $sourceFile.LastWriteTimeUtc)
        Write-KinetheraLog "Copied $($sourceFile.Name) (100%, $(Format-KinetheraTime $timer.Elapsed.TotalSeconds))"
    } finally {
        if ($outputStream) { $outputStream.Dispose() }
        if ($inputStream) { $inputStream.Dispose() }
        if (Test-Path -LiteralPath $part) { Remove-Item -LiteralPath $part -Force }
    }
}
function Copy-KinetheraDirectory([string]$Source, [string]$Destination) {
    $base = (Resolve-Path -LiteralPath $Source).Path.TrimEnd('\','/')
    Write-KinetheraLog "Synchronizing directory $base"
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    Get-ChildItem -LiteralPath $base -Force -Recurse -File | ForEach-Object {
        $relative = $_.FullName.Substring($base.Length + 1)
        Copy-KinetheraFile $_.FullName (Join-Path $Destination $relative)
    }
    Write-KinetheraLog "Directory synchronized: $Destination"
}
