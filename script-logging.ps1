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
    if ($Bytes -ge 1KB) { return ('{0:N1} KiB' -f ($Bytes / 1KB)) }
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
function Get-KinetheraTail([string]$Path, [int]$Count = 3) {
    if ($Path -and (Test-Path -LiteralPath $Path)) {
        Get-Content -LiteralPath $Path -Encoding UTF8 -Tail $Count -ErrorAction SilentlyContinue |
            ForEach-Object { $_.ToString().Trim() } | Where-Object { $_ }
    }
}
function Format-KinetheraDownload([long]$Bytes, [double]$Rate, [string]$Meter) {
    $progress = ''
    $eta = ''
    # Curl's progress meter uses CR-delimited rows; only display the latest
    # percentage and ETA, never concatenate raw columns onto the console.
    if ($Meter -match '^\s*(\d{1,3})\s+\S+\s+\d{1,3}\s+\S+\s+\d{1,3}\s+\S+') {
        $progress = "$($Matches[1])% | "
        $fields = $Meter.Trim() -split '\s+'
        if ($fields.Count -eq 12 -and $fields[10] -match '^\d{1,3}:\d{2}(:\d{2})?$') {
            $eta = " | ETA $($fields[10])"
        }
    }
    return "$progress$(Format-KinetheraSize $Bytes) downloaded | $(Format-KinetheraSize ([long][Math]::Max(0,$Rate)))/s$eta"
}
function Invoke-KinetheraProcess {
    param([string]$Label, [string]$FilePath, [string[]]$Arguments = @(),
          [string]$WorkingDirectory = (Get-Location).Path,
          [string]$ProgressPath, [string]$DownloadPath, [switch]$QuietOutput)
    $script:KinetheraCommandIndex++
    $prefix = Join-Path $script:KinetheraLogDir ('process-{0:D3}' -f $script:KinetheraCommandIndex)
    $stdout = "$prefix.stdout.log"
    $stderr = "$prefix.stderr.log"
    $commandLine = ($Arguments | ForEach-Object { Quote-KinetheraArgument $_ }) -join ' '
    Write-KinetheraLog "$Label"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    # Own the Process and its native handle directly. Start-Process -PassThru
    # can lose ExitCode on Windows PowerShell 5.1, especially after Refresh().
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $FilePath
    $info.Arguments = $commandLine
    $info.WorkingDirectory = $WorkingDirectory
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $info
    $outStream = $null
    $errStream = $null
    $outTask = $null
    $errTask = $null
    $started = $false
    $lastLines = @{}
    $lastDownload = 0L
    $lastTime = 0.0
    if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
        $lastDownload = (Get-Item -LiteralPath $DownloadPath).Length
    }
    try {
        $outStream = [IO.FileStream]::new($stdout, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1, $true)
        $errStream = [IO.FileStream]::new($stderr, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1, $true)
        $started = $process.Start()
        if (!$started) { throw "Could not start $FilePath" }
        # Drain both streams concurrently to avoid a full pipe deadlocking a child.
        $outTask = $process.StandardOutput.BaseStream.CopyToAsync($outStream)
        $errTask = $process.StandardError.BaseStream.CopyToAsync($errStream)
        while (!$process.WaitForExit(5000)) {
            $elapsed = $timer.Elapsed.TotalSeconds
            if ($DownloadPath) {
                $length = if (Test-Path -LiteralPath $DownloadPath) { (Get-Item -LiteralPath $DownloadPath).Length } else { 0L }
                $rate = [Math]::Max(0, $length - $lastDownload) / [Math]::Max(0.001, $elapsed - $lastTime)
                $meter = @(Get-KinetheraTail $stderr 5 | Where-Object { $_ -match '^\d{1,3}\s+\S+\s+\d{1,3}\s+' } | Select-Object -Last 1)
                Write-KinetheraLog "$Label | $(Format-KinetheraDownload $length $rate ($meter -join '')) | $(Format-KinetheraTime $elapsed) elapsed"
                $lastDownload = $length
                $lastTime = $elapsed
            } else {
                $changed = $false
                $sources = @($stderr, $ProgressPath)
                if (!$QuietOutput) { $sources = @($stdout) + $sources }
                foreach ($path in $sources) {
                    if (!$path) { continue }
                    $line = Get-KinetheraTail $path 1 | Select-Object -Last 1
                    if ($line -and $line -ne $lastLines[$path]) {
                        $lastLines[$path] = $line
                        $line = Format-KinetheraProgress $line
                        if ($line.Length -gt 180) { $line = $line.Substring(0,180) + '...' }
                        Write-KinetheraLog "  $line"
                        $changed = $true
                    }
                }
                if (!$changed) { Write-KinetheraLog "$Label | $(Format-KinetheraTime $elapsed) elapsed" }
            }
        }
        $process.WaitForExit()
        # Capture the real exit code before releasing the process handle. Do
        # not Refresh(), and never silently interpret an unavailable code as 0.
        $exitCode = $process.ExitCode
        $outTask.GetAwaiter().GetResult()
        $errTask.GetAwaiter().GetResult()
        $outStream.Flush()
        $errStream.Flush()
        if ($null -eq $exitCode) { throw "${Label}: unable to read native exit code. Logs: $prefix.*.log" }
        if ($exitCode -ne 0) {
            foreach ($path in @($stdout, $stderr)) {
                Get-KinetheraTail $path 8 | Where-Object { !$DownloadPath -or $_ -notmatch '^\d{1,3}\s+\S+\s+\d{1,3}\s+' } | ForEach-Object {
                    $line = $_
                    if ($line.Length -gt 250) { $line = $line.Substring(0,250) + '...' }
                    Write-KinetheraLog "  $line"
                }
            }
            throw "$Label failed (exit $exitCode). Logs: $prefix.*.log"
        }
        if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
            Write-KinetheraLog "  Downloaded $(Format-KinetheraSize (Get-Item -LiteralPath $DownloadPath).Length)"
        } elseif (!$QuietOutput) {
            foreach ($path in @($stdout, $stderr)) {
                $line = Get-KinetheraTail $path 1 | Select-Object -Last 1
                if ($line -and $line -ne $lastLines[$path]) {
                    if ($line.Length -gt 180) { $line = $line.Substring(0,180) + '...' }
                    Write-KinetheraLog "  $line"
                }
            }
        }
        Write-KinetheraLog "$Label completed ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds))"
    } finally {
        if ($started -and !$process.HasExited) { $process.Kill(); $process.WaitForExit() }
        if ($outTask) { try { $outTask.GetAwaiter().GetResult() } catch {} }
        if ($errTask) { try { $errTask.GetAwaiter().GetResult() } catch {} }
        if ($outStream) { $outStream.Dispose() }
        if ($errStream) { $errStream.Dispose() }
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
function Get-KinetheraHash([string]$Path) {
    Invoke-KinetheraJob "Verifying SHA-256 of $([IO.Path]::GetFileName($Path))" {
        param($File)
        $ErrorActionPreference = 'Stop'
        (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash
    } @($Path)
}
function Test-KinetheraHash([string]$Path, [string]$Expected) {
    if ((Get-KinetheraHash $Path) -ne $Expected) { throw "Invalid checksum for $Path" }
}
function Restore-KinetheraPartial([string]$Destination, [string]$Expected) {
    $part = "$Destination.part"
    if (!$Expected -or !(Test-Path -LiteralPath $part -PathType Leaf)) { return $false }
    Write-KinetheraLog "Checking existing partial file: $([IO.Path]::GetFileName($part))"
    if ((Get-KinetheraHash $part) -eq $Expected) {
        Move-Item -LiteralPath $part -Destination $Destination -Force
        Write-KinetheraLog "Recovered completed download; SHA-256 verified"
        return $true
    }
    Write-KinetheraLog 'Partial file is not complete or does not match; attempting resume'
    return $false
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
) {
            $eta = " | ETA $($fields[10])"
        }
    }
    return "$progress$(Format-KinetheraSize $Bytes) downloaded | $(Format-KinetheraSize ([long][Math]::Max(0,$Rate)))/s$eta"
}
function Invoke-KinetheraProcess {
    param([string]$Label, [string]$FilePath, [string[]]$Arguments = @(),
          [string]$WorkingDirectory = (Get-Location).Path,
          [string]$ProgressPath, [string]$DownloadPath, [switch]$QuietOutput)
    $script:KinetheraCommandIndex++
    $prefix = Join-Path $script:KinetheraLogDir ('process-{0:D3}' -f $script:KinetheraCommandIndex)
    $stdout = "$prefix.stdout.log"
    $stderr = "$prefix.stderr.log"
    $commandLine = ($Arguments | ForEach-Object { Quote-KinetheraArgument $_ }) -join ' '
    Write-KinetheraLog "$Label"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    # Own the Process and its native handle directly. Start-Process -PassThru
    # can lose ExitCode on Windows PowerShell 5.1, especially after Refresh().
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $FilePath
    $info.Arguments = $commandLine
    $info.WorkingDirectory = $WorkingDirectory
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $info
    $outStream = $null
    $errStream = $null
    $outTask = $null
    $errTask = $null
    $started = $false
    $lastLines = @{}
    $lastDownload = 0L
    $lastTime = 0.0
    if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
        $lastDownload = (Get-Item -LiteralPath $DownloadPath).Length
    }
    try {
        $outStream = [IO.FileStream]::new($stdout, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1, $true)
        $errStream = [IO.FileStream]::new($stderr, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1, $true)
        $started = $process.Start()
        if (!$started) { throw "Could not start $FilePath" }
        # Drain both streams concurrently to avoid a full pipe deadlocking a child.
        $outTask = $process.StandardOutput.BaseStream.CopyToAsync($outStream)
        $errTask = $process.StandardError.BaseStream.CopyToAsync($errStream)
        while (!$process.WaitForExit(5000)) {
            $elapsed = $timer.Elapsed.TotalSeconds
            if ($DownloadPath) {
                $length = if (Test-Path -LiteralPath $DownloadPath) { (Get-Item -LiteralPath $DownloadPath).Length } else { 0L }
                $rate = [Math]::Max(0, $length - $lastDownload) / [Math]::Max(0.001, $elapsed - $lastTime)
                $meter = @(Get-KinetheraTail $stderr 5 | Where-Object { $_ -match '^\d{1,3}\s+\S+\s+\d{1,3}\s+' } | Select-Object -Last 1)
                Write-KinetheraLog "$Label | $(Format-KinetheraDownload $length $rate ($meter -join '')) | $(Format-KinetheraTime $elapsed) elapsed"
                $lastDownload = $length
                $lastTime = $elapsed
            } else {
                $changed = $false
                $sources = @($stderr, $ProgressPath)
                if (!$QuietOutput) { $sources = @($stdout) + $sources }
                foreach ($path in $sources) {
                    if (!$path) { continue }
                    $line = Get-KinetheraTail $path 1 | Select-Object -Last 1
                    if ($line -and $line -ne $lastLines[$path]) {
                        $lastLines[$path] = $line
                        $line = Format-KinetheraProgress $line
                        if ($line.Length -gt 180) { $line = $line.Substring(0,180) + '...' }
                        Write-KinetheraLog "  $line"
                        $changed = $true
                    }
                }
                if (!$changed) { Write-KinetheraLog "$Label | $(Format-KinetheraTime $elapsed) elapsed" }
            }
        }
        $process.WaitForExit()
        # Capture the real exit code before releasing the process handle. Do
        # not Refresh(), and never silently interpret an unavailable code as 0.
        $exitCode = $process.ExitCode
        $outTask.GetAwaiter().GetResult()
        $errTask.GetAwaiter().GetResult()
        $outStream.Flush()
        $errStream.Flush()
        if ($null -eq $exitCode) { throw "${Label}: unable to read native exit code. Logs: $prefix.*.log" }
        if ($exitCode -ne 0) {
            foreach ($path in @($stdout, $stderr)) {
                Get-KinetheraTail $path 8 | Where-Object { !$DownloadPath -or $_ -notmatch '^\d{1,3}\s+\S+\s+\d{1,3}\s+' } | ForEach-Object {
                    $line = $_
                    if ($line.Length -gt 250) { $line = $line.Substring(0,250) + '...' }
                    Write-KinetheraLog "  $line"
                }
            }
            throw "$Label failed (exit $exitCode). Logs: $prefix.*.log"
        }
        if ($DownloadPath -and (Test-Path -LiteralPath $DownloadPath)) {
            Write-KinetheraLog "  Downloaded $(Format-KinetheraSize (Get-Item -LiteralPath $DownloadPath).Length)"
        } elseif (!$QuietOutput) {
            foreach ($path in @($stdout, $stderr)) {
                $line = Get-KinetheraTail $path 1 | Select-Object -Last 1
                if ($line -and $line -ne $lastLines[$path]) {
                    if ($line.Length -gt 180) { $line = $line.Substring(0,180) + '...' }
                    Write-KinetheraLog "  $line"
                }
            }
        }
        Write-KinetheraLog "$Label completed ($(Format-KinetheraTime $timer.Elapsed.TotalSeconds))"
    } finally {
        if ($started -and !$process.HasExited) { $process.Kill(); $process.WaitForExit() }
        if ($outTask) { try { $outTask.GetAwaiter().GetResult() } catch {} }
        if ($errTask) { try { $errTask.GetAwaiter().GetResult() } catch {} }
        if ($outStream) { $outStream.Dispose() }
        if ($errStream) { $errStream.Dispose() }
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
function Get-KinetheraHash([string]$Path) {
    Invoke-KinetheraJob "Verifying SHA-256 of $([IO.Path]::GetFileName($Path))" {
        param($File)
        $ErrorActionPreference = 'Stop'
        (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash
    } @($Path)
}
function Test-KinetheraHash([string]$Path, [string]$Expected) {
    if ((Get-KinetheraHash $Path) -ne $Expected) { throw "Invalid checksum for $Path" }
}
function Restore-KinetheraPartial([string]$Destination, [string]$Expected) {
    $part = "$Destination.part"
    if (!$Expected -or !(Test-Path -LiteralPath $part -PathType Leaf)) { return $false }
    Write-KinetheraLog "Checking existing partial file: $([IO.Path]::GetFileName($part))"
    if ((Get-KinetheraHash $part) -eq $Expected) {
        Move-Item -LiteralPath $part -Destination $Destination -Force
        Write-KinetheraLog "Recovered completed download; SHA-256 verified"
        return $true
    }
    Write-KinetheraLog 'Partial file is not complete or does not match; attempting resume'
    return $false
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
