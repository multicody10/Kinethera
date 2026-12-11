param([switch]$NoVideo,[switch]$AudioModelOnly,[switch]$WanQ6,[switch]$WanQ8,[switch]$EncoderQ8,[switch]$Parallel,[string]$EvidenceDirectory)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\script-logging.ps1"
Initialize-KinetheraLog 'setup' $PSScriptRoot
$root = Join-Path $PSScriptRoot 'runtime'
New-Item -ItemType Directory -Force $root | Out-Null
$downloads = [System.Collections.Generic.List[object]]::new()
function Receive-KinetheraFile {
    param($url,$name,$sha)
    $dest = Join-Path $root $name
    if (!(Test-Path -LiteralPath $dest)) {
        if (!(Restore-KinetheraPartial $dest $sha)) {
            Invoke-KinetheraProcess -Label "Downloading $name (resume enabled)" -FilePath (Get-Command curl.exe).Source -Arguments @('-fL','--retry','3','-C','-','-o',"$dest.part",$url) -DownloadPath "$dest.part"
            if ($sha) { Test-KinetheraHash "$dest.part" $sha }
            Move-Item -LiteralPath "$dest.part" -Destination $dest -Force
        }
        Write-KinetheraLog "Installed $name"
    } else {
        Write-KinetheraLog "Using cached $name"
        if ($sha) { Test-KinetheraHash $dest $sha }
    }
}
function Get-KinetheraFile($url,$name,$sha) {
    $downloads.Add([pscustomobject]@{Url=$url; Name=$name; Sha=$sha})
    if (!$Parallel) {
        Receive-KinetheraFile $url $name $sha
        if ($name.EndsWith('.zip')) { Expand-KinetheraArchive (Join-Path $root $name) $root }
    }
}
function Complete-KinetheraDownloads {
    if ($Parallel) {
    if ($PSVersionTable.PSVersion.Major -lt 7) { throw 'Parallel setup requires PowerShell 7.' }
    $worker = ${function:Receive-KinetheraFile}.ToString()
    $scriptRoot = $PSScriptRoot
    $results = @($downloads | ForEach-Object -Parallel {
        $item = $_
        try {
            $ErrorActionPreference = 'Stop'
            $root = $using:root
            $scriptRoot = $using:scriptRoot
            . (Join-Path $scriptRoot 'script-logging.ps1')
            Initialize-KinetheraLog "download-$($item.Name)" $scriptRoot
            & ([scriptblock]::Create($using:worker)) $item.Url $item.Name $item.Sha
            [pscustomobject]@{Name=$item.Name; Success=$true; Error=''}
        } catch {
            [pscustomobject]@{Name=$item.Name; Success=$false; Error=$_.ToString()}
        }
    } -ThrottleLimit 3)
    $failed = @($results | Where-Object { !$_.Success })
    if ($results.Count -ne $downloads.Count -or $failed.Count) {
        throw ("Parallel downloads failed: " + (($failed | ForEach-Object { "$($_.Name): $($_.Error)" }) -join '; '))
    }
    # Extract in the original order to avoid collisions between archives.
    foreach ($item in $downloads) {
        if ($item.Name.EndsWith('.zip')) { Expand-KinetheraArchive (Join-Path $root $item.Name) $root }
    }
    }
    if ($EvidenceDirectory) {
        New-Item -ItemType Directory -Path $EvidenceDirectory -Force | Out-Null
        $downloads | Select-Object Name,Url,@{n='SHA256';e={$_.Sha}},@{n='Bytes';e={(Get-Item -LiteralPath (Join-Path $root $_.Name)).Length}} | Export-Csv -LiteralPath (Join-Path $EvidenceDirectory 'runtime-downloads.csv') -NoTypeInformation -Encoding UTF8
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $entries = foreach ($item in $downloads) {
            if (!$item.Name.EndsWith('.zip')) { continue }
            $zip = [IO.Compression.ZipFile]::OpenRead((Join-Path $root $item.Name))
            try {
                foreach ($entry in $zip.Entries) {
                    [pscustomobject]@{Archive=$item.Name; Path=$entry.FullName; Bytes=$entry.Length}
                }
            } finally { $zip.Dispose() }
        }
        if ($entries) { $entries | Export-Csv -LiteralPath (Join-Path $EvidenceDirectory 'runtime-archive-entries.csv') -NoTypeInformation -Encoding UTF8 }
    }
}
try {
$gh = 'https://github.com'
$hf = 'https://huggingface.co'
# Optional, independent downloads; preserve the original Q4 models.
if ($WanQ6 -or $WanQ8 -or $EncoderQ8) {
    if ($WanQ6) { Get-KinetheraFile "$hf/QuantStack/Wan2.2-TI2V-5B-GGUF/resolve/57437632ddd08bdcbd1508c866aa22e126ed51d2/Wan2.2-TI2V-5B-Q6_K.gguf" wan-q6.gguf 355f6bee35c4c6cbd0f275112619fe8ac6f7b9b067b885723667b3bde29497c3 }
    if ($WanQ8) { Get-KinetheraFile "$hf/QuantStack/Wan2.2-TI2V-5B-GGUF/resolve/874a2a30dfd02a6e3c91a4d097bdcf0a6ff66219/Wan2.2-TI2V-5B-Q8_0.gguf" wan-q8.gguf 57bece983817ab2f957546683bb670f13be7d99022d45674840cd999a050ea8f }
    if ($EncoderQ8) { Get-KinetheraFile "$hf/city96/umt5-xxl-encoder-gguf/resolve/986f6ea1e12ecd8fe3d3e6f72bfe90775892cb6c/umt5-xxl-encoder-Q8_0.gguf" umt5-q8.gguf 2521d4de0bf9e1cc6549866463ceae85e4ec3239bc6063f7488810be39033bbc }
    Complete-KinetheraDownloads
    Write-KinetheraLog 'Optional model setup complete. Run package.ps1 to synchronize the runtime.'
    return
}
$sd = "$gh/leejet/stable-diffusion.cpp/releases/download/master-1221-9e2415c"
$voice = "$hf/rhasspy/piper-voices/resolve/main/en/en_US/ljspeech/high/en_US-ljspeech-high.onnx"
if (!$NoVideo -or $AudioModelOnly) {
    Get-KinetheraFile "$hf/webui/riffusion-model-v1/resolve/main/riffusion-model-v1-fp16.safetensors" riffusion.safetensors 683d2698309fc3a3305bc1ebf68e5b4bc356be89eef42caaa6dd1f6e2ec05e5a
}
if ($AudioModelOnly) { Complete-KinetheraDownloads; Write-KinetheraLog 'Audio model setup complete'; return }
Get-KinetheraFile "$gh/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip" piper.zip f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea
Get-KinetheraFile "$voice.json" ljspeech.onnx.json 7e1f4634af596d83cca997fb7a931ba80b70f8a316a2655ee69c55365e0ace14
Get-KinetheraFile $voice ljspeech.onnx 5d4f08ba6a2a48c44592eed3ce56bf85e9de3dd4e20df90541ae68a8310c029a
Get-KinetheraFile "$gh/DanielSWolf/rhubarb-lip-sync/releases/download/v1.14.0/Rhubarb-Lip-Sync-1.14.0-Windows.zip" rhubarb.zip 62fa416a8d5e382a3828ee4bef358ce520d0b4cabdeaea75a7ac266d098d1fe3
if (!$NoVideo) {
    Get-KinetheraFile "$sd/sd-master-9e2415c-bin-win-cuda12-x64.zip" sd.zip d1113ee454c9f4304b27096e98c2b276bf3b3b69c7dcc504bd45512fb36e30ad
    Get-KinetheraFile "$sd/cudart-sd-bin-win-cu12-x64.zip" cuda.zip fe20366827d357c00797eebb58244dddab7fd9a348d70090c3871004c320f38d
    Get-KinetheraFile "$hf/QuantStack/Wan2.2-TI2V-5B-GGUF/resolve/main/Wan2.2-TI2V-5B-Q4_K_M.gguf" wan.gguf 95b19697b7f98e65b0a543640e9ca7b4dfec32e2a6e3731e8e10708be52655e2
    Get-KinetheraFile "$hf/city96/umt5-xxl-encoder-gguf/resolve/main/umt5-xxl-encoder-Q4_K_M.gguf" umt5.gguf 17cf97a5bbbc60a646d6105b832b6f657ce904a8a1ad970e4b59df0c67584a40
    Get-KinetheraFile "$hf/Comfy-Org/Wan_2.2_ComfyUI_Repackaged/resolve/main/split_files/vae/wan2.2_vae.safetensors" vae.safetensors e40321bd36b9709991dae2530eb4ac303dd168276980d3e9bc4b6e2b75fed156
}

Complete-KinetheraDownloads
Write-KinetheraLog 'Runtime setup complete'
} catch {
    Write-KinetheraLog "FAILED: $_"
    throw
}
