$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$root = Join-Path $PSScriptRoot 'runtime'
New-Item -ItemType Directory -Force -Path $root | Out-Null
function Install-Enhancer($name, $url, $exe) {
    $dest = Join-Path $root $name
    if (Test-Path -LiteralPath (Join-Path $dest $exe)) { Write-Host "$name already installed"; return }
    $zip = Join-Path $root "$name.zip"
    $extract = Join-Path $root "$name-extract-$([guid]::NewGuid().ToString('N'))"
    Write-Host "Downloading $name from its official pinned release"
    curl.exe -fL --retry 3 -o "$zip.part" $url
    if ($LASTEXITCODE -ne 0) { throw "Download failed: $name" }
    Move-Item -LiteralPath "$zip.part" -Destination $zip -Force
    Expand-Archive -LiteralPath $zip -DestinationPath $extract -Force
    $binary = Get-ChildItem -LiteralPath $extract -Recurse -File -Filter $exe | Select-Object -First 1
    if (!$binary) { throw "Archive did not contain $exe" }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Get-ChildItem -LiteralPath $binary.Directory.FullName -Force | Copy-Item -Destination $dest -Recurse -Force
    Remove-Item -LiteralPath $extract -Recurse -Force
    Write-Host "Installed $name"
}
Install-Enhancer 'rife' 'https://github.com/nihui/rife-ncnn-vulkan/releases/download/20221029/rife-ncnn-vulkan-20221029-windows.zip' 'rife-ncnn-vulkan.exe'
Install-Enhancer 'realesrgan' 'https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip' 'realesrgan-ncnn-vulkan.exe'
Write-Host 'Optional enhancements installed. Run package.ps1 to copy them into the portable package.'
