$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Repo = if ($env:FOLIO_REPO) { $env:FOLIO_REPO } else { 'SilverBoi78/folio' }
$Api = if ($env:FOLIO_API) { $env:FOLIO_API } else { 'https://api.github.com' }
$InstallDir = Join-Path $env:ProgramFiles 'Folio Server'
$Exe = Join-Path $InstallDir 'folio-server.exe'
$Data = Join-Path $env:ProgramData 'Folio Server'
$TaskName = 'Folio Server'
$Port = 8443

function Fail($message) {
    Write-Host "folio-server install: $message" -ForegroundColor Red
    exit 1
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    Fail 'this sets up a background service, so run it from PowerShell opened with "Run as administrator".'
}
if (-not [Environment]::Is64BitOperatingSystem) { Fail 'the server needs 64-bit Windows.' }

[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

Write-Host 'Looking up the latest Folio release...'
try {
    $release = Invoke-RestMethod -Uri "$Api/repos/$Repo/releases/latest" -Headers @{ 'User-Agent' = 'folio-install' }
} catch {
    Fail "couldn't reach GitHub. Check the connection, or download folio-server-windows-x86_64.exe from https://github.com/$Repo/releases."
}
$name = 'folio-server-windows-x86_64.exe'
$asset = $release.assets | Where-Object { $_.name -eq $name } | Select-Object -First 1
$sumAsset = $release.assets | Where-Object { $_.name -eq "$name.sha256" } | Select-Object -First 1
if (-not $asset -or -not $sumAsset) { Fail "release $($release.tag_name) has no Windows server." }

$download = Join-Path ([IO.Path]::GetTempPath()) $name
Write-Host "Downloading folio-server $($release.tag_name)..."
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $download -UseBasicParsing
$sumFile = "$download.sha256"
Invoke-WebRequest -Uri $sumAsset.browser_download_url -OutFile $sumFile -UseBasicParsing
$expected = ((Get-Content -Raw $sumFile).Trim() -split '\s+')[0]
Remove-Item $sumFile -ErrorAction SilentlyContinue
$actual = (Get-FileHash -Algorithm SHA256 $download).Hash
if ($actual -ne $expected.ToUpperInvariant()) {
    Remove-Item $download -ErrorAction SilentlyContinue
    Fail "the download doesn't match its checksum. Try again."
}

$task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if ($task) {
    Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
    Get-Process folio-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe } | Stop-Process -Force
    Start-Sleep -Seconds 1
}
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Move-Item -Force $download $Exe

$fresh = -not (Test-Path (Join-Path $Data 'folio.toml'))
if ($fresh) {
    New-Item -ItemType Directory -Force -Path $Data | Out-Null
    icacls $Data /inheritance:r /grant:r 'SYSTEM:(OI)(CI)F' 'Administrators:(OI)(CI)F' | Out-Null
    & $Exe --data $Data init --lan | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail 'setting up the data folder failed.' }
}

$action = New-ScheduledTaskAction -Execute $Exe -Argument "--data `"$Data`" serve" -WorkingDirectory $InstallDir
$trigger = New-ScheduledTaskTrigger -AtStartup
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Principal $principal -Settings $settings `
    -Description 'Keeps Folio workspaces in sync for the people on this network.' -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName

$listen = Select-String -Path (Join-Path $Data 'folio.toml') -Pattern '^listen = ".*:(\d+)"$' | Select-Object -First 1
if ($listen) { $Port = [int]$listen.Matches[0].Groups[1].Value }
if (-not (Get-NetFirewallRule -DisplayName 'Folio Server' -ErrorAction SilentlyContinue)) {
    New-NetFirewallRule -DisplayName 'Folio Server' -Direction Inbound -Protocol TCP -LocalPort $Port `
        -Action Allow -Profile Private, Domain | Out-Null
    Write-Host "Allowed port $Port through Windows Firewall on private networks."
}

Write-Host ''
Write-Host "folio-server $($release.tag_name) is running in the background and starts with Windows." -ForegroundColor Green

$users = & $Exe --data $Data user list 2>$null
if ($users -match '^No accounts yet') {
    Write-Host ''
    $username = Read-Host 'Make your account now. Username (leave empty to skip)'
    if ($username) {
        & $Exe --data $Data user add $username
    }
}

Write-Host ''
Write-Host 'In Folio, choose Add a server and paste this address:'
Write-Host "  $(& $Exe --data $Data address)"
Write-Host ''
Write-Host 'Give this computer a fixed address on your network (a DHCP reservation in your router), so the'
Write-Host 'address keeps working. If the network is set to Public in Windows, switch it to Private so others can connect.'
Write-Host ''
Write-Host 'Admin commands, from PowerShell as administrator:'
Write-Host "  & '$Exe' --data '$Data' user add <username>"
Write-Host "  & '$Exe' --data '$Data' invite"
