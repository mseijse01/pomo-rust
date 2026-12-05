# Install the latest pomo release on Windows.
#   irm https://raw.githubusercontent.com/mseijse01/pomo-rust/main/install.ps1 | iex
# Set $env:POMO_INSTALL_DIR to choose where pomo.exe goes (default: %LOCALAPPDATA%\pomo\bin).
$ErrorActionPreference = 'Stop'

$repo = 'mseijse01/pomo-rust'
$installDir = if ($env:POMO_INSTALL_DIR) { $env:POMO_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'pomo\bin' }

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'pomo: only 64-bit Windows is supported.'
}

$asset = 'pomo-x86_64-pc-windows-msvc.zip'
$url = "https://github.com/$repo/releases/latest/download/$asset"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null

try {
    Write-Host "Downloading $asset..."
    $zip = Join-Path $tmp $asset
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    # GitHub serves the .sha256 as binary, so Content may be a byte array
    $content = (Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256").Content
    if ($content -is [byte[]]) { $content = [Text.Encoding]::ASCII.GetString($content) }
    $expected = ($content.Trim() -split '\s+')[0]
    $actual = (Get-FileHash $zip -Algorithm SHA256).Hash
    # -ne is case-insensitive, so the lowercase file hash matches
    if ($actual -ne $expected) { throw 'pomo: checksum mismatch, aborting.' }

    Expand-Archive -Path $zip -DestinationPath $tmp -Force
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    Move-Item -Path (Join-Path $tmp 'pomo.exe') -Destination (Join-Path $installDir 'pomo.exe') -Force
    Write-Host "Installed pomo to $installDir\pomo.exe"

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($userPath -split ';') -notcontains $installDir) {
        [Environment]::SetEnvironmentVariable('Path', "$installDir;$userPath", 'User')
        Write-Host 'Added it to your user PATH. Open a new terminal to use pomo.'
    }
}
finally {
    Remove-Item -Recurse -Force $tmp
}
