<#
  Installs the whole tiling desktop from this repo. Run from the repo folder (it asks for admin):

    powershell -ExecutionPolicy Bypass -File .\install-desktop.ps1

  1. komorebi + whkd with this repo's config            (komorebi\install-komorebi.ps1)
  2. YASB 3.0 + the customised yasbelestia frame         -> %USERPROFILE%\.config\yasb
  3. workspace-slide (Alt+1..5 sliding) and taskbar-hider -> %USERPROFILE%\.config\..., started at logon
  2b. YASB is pinned in winget, so `winget upgrade --all` leaves it alone
  4. KomorebiControl: starts/stops/restarts komorebi, whkd and YASB together, from admin scheduled tasks
     + KomorebiWatchdog (at logon): starts all three, and restarts them when komorebi freezes
  5. starts everything

  Existing files and folders are backed up as <name>.backup-<timestamp>.
  -SkipWinget: the programs are already installed.
#>
param([switch]$SkipWinget)
$ErrorActionPreference = 'Stop'

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
  $a = "-NoExit -ExecutionPolicy Bypass -File `"$PSCommandPath`""
  if ($SkipWinget) { $a += ' -SkipWinget' }
  Start-Process powershell -Verb RunAs -ArgumentList $a
  return
}

$here   = $PSScriptRoot
$stamp  = Get-Date -Format 'yyyyMMdd-HHmmss'
$config = Join-Path $env:USERPROFILE '.config'
function Write-Step($t) { Write-Host "`n==> $t" -ForegroundColor Magenta }
function Backup($path) {
  if (Test-Path $path) {
    Move-Item $path "$path.backup-$stamp" -Force
    Write-Host "    backup: $path.backup-$stamp" -ForegroundColor DarkGray
  }
}

# 1. komorebi + whkd (runs inline, since this window is already admin)
& "$here\komorebi\install-komorebi.ps1" -SkipWinget:$SkipWinget

# 2. YASB and the frame
if (-not $SkipWinget) {
  Write-Step 'Installing YASB (winget)'
  winget install --id AmN.yasb -e --accept-source-agreements --accept-package-agreements --disable-interactivity
}
# YASB 3.0 is an alpha: pin it so `winget upgrade --all` can't update it and break the frame.
# Update on purpose with: winget upgrade AmN.yasb --force
winget pin add --id AmN.yasb -e --accept-source-agreements | Out-Null
Write-Host '    YASB pinned in winget (update it with: winget upgrade AmN.yasb --force)'
Get-Process yasb -ErrorAction SilentlyContinue | Stop-Process -Force

Write-Step 'YASB config (yasbelestia frame)'
$yasb = Join-Path $config 'yasb'
Backup $yasb
Copy-Item "$here\yasb" $yasb -Recurse -Force
Write-Host "    $yasb"

$data = Join-Path $env:LOCALAPPDATA 'YASB\data\ashbornxs.yasbelestia\FrameWelcome'
if (-not (Test-Path "$data\settings.json")) {
  New-Item -ItemType Directory -Force $data | Out-Null
  Copy-Item "$here\yasb-settings\settings.json" "$data\settings.json"
  Write-Host "    theme settings: $data\settings.json"
}

Write-Step 'matugen (wallpaper colours)'
$matugen = (Get-Command matugen -ErrorAction SilentlyContinue) -or (Test-Path "$env:USERPROFILE\.cargo\bin\matugen.exe") -or (Test-Path "$env:USERPROFILE\.local\bin\matugen.exe")
if ($matugen) { Write-Host '    already installed' }
elseif (Get-Command cargo -ErrorAction SilentlyContinue) { cargo install matugen }
else {
  Write-Host '    Not installed, and there is no Windows build to download. The frame still works with its saved colours.' -ForegroundColor Yellow
  Write-Host '    For colours from the wallpaper: winget install Rustlang.Rustup, then: cargo install matugen' -ForegroundColor Yellow
}

# 3. workspace-slide and taskbar-hider, started at logon
Write-Step 'workspace-slide and taskbar-hider'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
foreach ($t in @(
    @{ Name = 'workspace-slide'; Key = 'WorkspaceSlide'; Sta = '-STA ' },
    @{ Name = 'taskbar-hider';   Key = 'TaskbarHider';   Sta = '' })) {
  $dir = Join-Path $config $t.Name
  New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item "$here\tools\$($t.Name)\$($t.Name).ps1" $dir -Force
  # conhost --headless: with Windows Terminal as the default terminal, -WindowStyle Hidden still leaves a window open
  $cmd = "conhost.exe --headless powershell.exe -NoProfile $($t.Sta)-ExecutionPolicy Bypass -WindowStyle Hidden -File `"$dir\$($t.Name).ps1`""
  Set-ItemProperty $run $t.Key $cmd
  Write-Host "    $dir (at logon)"
}
if (-not (Test-Path "$config\workspace-slide\style")) { Set-Content "$config\workspace-slide\style" 'slide' -NoNewline }

# 4. KomorebiControl
Write-Step 'KomorebiControl'
$build = Join-Path $env:TEMP "KomorebiControl-$stamp"
New-Item -ItemType Directory -Force $build | Out-Null
Copy-Item "$here\tools\KomorebiControl\*" $build
Push-Location $build
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /optimize /win32icon:kc.ico `
  /r:System.Windows.Forms.dll /r:System.Drawing.dll /out:KomorebiControl.exe KomorebiControl.cs
Pop-Location
if (-not (Test-Path "$build\KomorebiControl.exe")) { throw 'KomorebiControl did not build.' }
& "$build\setup-admin.ps1" -User "$env:USERDOMAIN\$env:USERNAME"
if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw 'KomorebiControl setup failed; see setup.log in ' + $build }

# 4b. KomorebiWatchdog: unelevated, at logon; starts komorebi, whkd and YASB, then runs \Komorebi\Restart when komorebi stops answering
$wd = Join-Path $env:LOCALAPPDATA 'Programs\KomorebiWatchdog'
New-Item -ItemType Directory -Force $wd | Out-Null
Push-Location $build
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /optimize /win32icon:kc.ico /r:System.Windows.Forms.dll /r:System.Drawing.dll `
  /out:"$wd\KomorebiWatchdog.exe" KomorebiWatchdog.cs
Pop-Location
if (-not (Test-Path "$wd\KomorebiWatchdog.exe")) { throw 'KomorebiWatchdog did not build.' }
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'KomorebiWatchdog' "`"$wd\KomorebiWatchdog.exe`""
Write-Host "    $wd (at logon)"

# 5. start komorebi, whkd and YASB (YASB unelevated). workspace-slide and taskbar-hider start at the next logon:
#    started from this admin window they would run elevated.
Write-Step 'Starting'
Start-ScheduledTask -TaskPath '\Komorebi\' -TaskName 'Restart'

Write-Host "`nDone. komorebi, whkd and YASB now start at every logon; KomorebiControl is in the Start menu." -ForegroundColor Green
Write-Host 'Sign out and back in once, so workspace-slide, taskbar-hider and the watchdog start as your normal user.'
Write-Host 'On the first start YASB opens the theme guide: it installs the fonts and turns on taskbar auto-hide.'
