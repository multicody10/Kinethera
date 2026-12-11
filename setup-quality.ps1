$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
. "$PSScriptRoot\script-logging.ps1"
Initialize-KinetheraLog 'setup-quality' $PSScriptRoot
$root = Join-Path $PSScriptRoot 'runtime'
New-Item -ItemType Directory -Force -Path $root | Out-Null
function Install-Enhancer($name, $url, $exe) {
    $dest = Join-Path $root $name
    if (Test-Path -LiteralPath (Join-Path $dest $exe)) { Write-KinetheraLog "$name already installed"; return }
    $zip = Join-Path $root "$name.zip"
    $extract = Join-Path $root "$name-extract-$([guid]::NewGuid().ToString('N'))"
    if (!(Test-Path -LiteralPath $zip)) {
        Invoke-KinetheraProcess -Label "Downloading $name from pinned release" -FilePath (Get-Command curl.exe).Source -Arguments @('-fL','--retry','3','-o',"$zip.part",$url) -DownloadPath "$zip.part"
        Move-Item -LiteralPath "$zip.part" -Destination $zip -Force
    } else { Write-KinetheraLog "Using cached $name archive" }
    Expand-KinetheraArchive $zip $extract
    $binary = Get-ChildItem -LiteralPath $extract -Recurse -File -Filter $exe | Select-Object -First 1
    if (!$binary) { throw "Archive did not contain $exe" }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Copy-KinetheraDirectory $binary.Directory.FullName $dest
    Invoke-KinetheraJob "Cleaning extracted $name files" {
        param($Path)
        $ErrorActionPreference = 'Stop'
        Remove-Item -LiteralPath $Path -Recurse -Force
    } @($extract) | Out-Null
    Write-KinetheraLog "Installed $name"
}
try {
Install-Enhancer 'rife' 'https://github.com/nihui/rife-ncnn-vulkan/releases/download/20221029/rife-ncnn-vulkan-20221029-windows.zip' 'rife-ncnn-vulkan.exe'
Install-Enhancer 'realesrgan' 'https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip' 'realesrgan-ncnn-vulkan.exe'
Write-KinetheraLog 'Optional enhancements installed. Run package.ps1 to copy them into the portable package.'
} catch {
    Write-KinetheraLog "FAILED: $_"
    throw
}
