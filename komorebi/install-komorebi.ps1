<#
  Installs komorebi + whkd with this repo's exact config and starts them at logon.
  Run from the repo folder (it asks for admin):

    powershell -ExecutionPolicy Bypass -File .\komorebi\install-komorebi.ps1

  - winget: LGUG2Z.komorebi, LGUG2Z.whkd
  - %USERPROFILE%\komorebi.json, %USERPROFILE%\applications.json, %USERPROFILE%\.config\whkdrc
    (existing files are backed up as <file>.backup-<timestamp>)
  - Scheduled task \Komorebi\Start: at your logon, with highest privileges, runs
    komorebic-no-console.exe start --whkd (admin, so it can tile admin windows too)
#>
param([switch]$SkipWinget)
$ErrorActionPreference = 'Stop'

# Re-launch elevated: the logon task needs admin to register.
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
  $a = "-NoExit -ExecutionPolicy Bypass -File `"$PSCommandPath`""
  if ($SkipWinget) { $a += ' -SkipWinget' }
  Start-Process powershell -Verb RunAs -ArgumentList $a
  return
}

$here  = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
function Write-Step($t) { Write-Host "`n==> $t" -ForegroundColor Magenta }
function Install-Config($src, $dst) {
  if (Test-Path $dst) { Copy-Item $dst "$dst.backup-$stamp" -Force; Write-Host "    backup: $dst.backup-$stamp" -ForegroundColor DarkGray }
  New-Item -ItemType Directory -Force (Split-Path $dst) | Out-Null
  Copy-Item $src $dst -Force
  Write-Host "    $dst"
}

if (-not $SkipWinget) {
  Write-Step 'Installing komorebi and whkd (winget)'
  winget install --id LGUG2Z.komorebi -e --accept-source-agreements --accept-package-agreements --disable-interactivity
  winget install --id LGUG2Z.whkd -e --accept-source-agreements --accept-package-agreements --disable-interactivity
}

Write-Step 'Config files'
Install-Config "$here\komorebi.json"     "$env:USERPROFILE\komorebi.json"
Install-Config "$here\applications.json" "$env:USERPROFILE\applications.json"
Install-Config "$here\whkdrc"            "$env:USERPROFILE\.config\whkdrc"

$bin = 'C:\Program Files\komorebi\bin'
$exe = Join-Path $bin 'komorebic-no-console.exe'
if (-not (Test-Path $exe)) { throw "komorebi not found at $bin. Did the winget install finish?" }

Write-Step 'Logon task \Komorebi\Start'
$user = "$env:USERDOMAIN\$env:USERNAME"
$action    = New-ScheduledTaskAction -Execute $exe -Argument 'start --whkd' -WorkingDirectory $env:USERPROFILE
$trigger   = New-ScheduledTaskTrigger -AtLogOn -User $user
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest
$settings  = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
Register-ScheduledTask -TaskPath '\Komorebi\' -TaskName 'Start' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
Write-Host "    runs: $exe start --whkd"

Write-Step 'Checking config and starting komorebi now'
$env:Path = "$bin;C:\Program Files\whkd\bin;$env:Path"
& "$bin\komorebic.exe" check
Start-ScheduledTask -TaskPath '\Komorebi\' -TaskName 'Start'

Write-Host "`nDone. komorebi + whkd start at every logon." -ForegroundColor Green
Write-Host 'Shortcuts: see whkdrc (alt+arrows focus, alt+-/+ resize, alt+1..5 workspaces, alt+i cheat sheet).'
Write-Host 'Note: whkdrc opens Brave from C:\Program Files\BraveSoftware\... with alt+b; change it if Brave lives elsewhere.'
