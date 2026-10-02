$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Repo = if ($env:FOLIO_REPO) { $env:FOLIO_REPO } else { 'SilverBoi78/folio' }
$Api = if ($env:FOLIO_API) { $env:FOLIO_API } else { 'https://api.github.com' }

function Fail($message) {
    Write-Host "folio install: $message" -ForegroundColor Red
    exit 1
}

if (-not [Environment]::Is64BitOperatingSystem) {
    Fail 'Folio for Windows needs a 64-bit version of Windows.'
}

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

Write-Host 'Looking up the latest Folio release...'
try {
    $release = Invoke-RestMethod -Uri "$Api/repos/$Repo/releases/latest" -Headers @{ 'User-Agent' = 'folio-install' }
} catch {
    Fail "couldn't reach GitHub. Check your connection, or download Folio from https://github.com/$Repo/releases."
}

$asset = $release.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
if (-not $asset) { Fail "release $($release.tag_name) has no Windows installer." }

$setup = Join-Path ([IO.Path]::GetTempPath()) $asset.name
Write-Host "Downloading Folio $($release.tag_name)..."
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $setup -UseBasicParsing

Write-Host 'Installing...'
$process = Start-Process -FilePath $setup -ArgumentList '/S' -Wait -PassThru
Remove-Item $setup -ErrorAction SilentlyContinue
if ($process.ExitCode -ne 0) { Fail "the installer stopped with code $($process.ExitCode)." }

Write-Host ''
Write-Host "Folio $($release.tag_name) is installed. Open it from the Start menu." -ForegroundColor Green
