# Installs aspiq-desktop and makes it the one thing that starts the tiling desktop at login.
#
#   install.ps1              build (if cargo is there), install aspiq-desktop and aspiq-bar, switch the login entries
#                            over, add the "Aspiq Restart" shortcuts, start it
#   install.ps1 -Uninstall   put the old login entries back (KomorebiWatchdog, TaskbarHider, WorkspaceSlide) and stop it
#
# Replaces these HKCU Run entries: KomorebiWatchdog, TaskbarHider, WorkspaceSlide (their values are saved to
# %LOCALAPPDATA%\AspiqDesktop\run-keys-backup.json first). Needs no admin. komorebi, whkd and YASB keep running.
param([switch]$Uninstall)

$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Programs\AspiqDesktop'
$data = Join-Path $env:LOCALAPPDATA 'AspiqDesktop'
$backup = Join-Path $data 'run-keys-backup.json'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$old = 'KomorebiWatchdog', 'TaskbarHider', 'WorkspaceSlide'
# Explorer holds HKCU Run entries back for several seconds after sign-in; 0 starts us with the desktop. We stay a Run
# entry (not a logon task) because komorebi only gets focus permission when Explorer started us.
$serialize = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize'
$serializeMark = Join-Path $data 'serialize-created-by-install'

function Stop-OldTools {
    Get-Process KomorebiWatchdog -ErrorAction SilentlyContinue | Stop-Process -Force
    Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" |
        Where-Object { $_.CommandLine -match 'taskbar-hider\.ps1|workspace-slide\.ps1' } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

if ($Uninstall) {
    Get-Process aspiq-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" |
        Where-Object { $_.CommandLine -match 'workspace-slide\.ps1' } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Remove-ItemProperty $run -Name AspiqDesktop -ErrorAction SilentlyContinue
    if (Test-Path $serializeMark) {
        Remove-Item $serialize -Recurse -ErrorAction SilentlyContinue
        Remove-Item $serializeMark
        'Explorer startup delay back to the Windows default'
    }
    if (Test-Path $backup) {
        $saved = Get-Content $backup -Raw | ConvertFrom-Json
        foreach ($p in $saved.PSObject.Properties) {
            Set-ItemProperty $run -Name $p.Name -Value $p.Value
            # start it again now, the way the Run key would
            Start-Process cmd.exe -ArgumentList "/c start `"`" $($p.Value)" -WindowStyle Hidden
        }
        'Old login entries restored and started: ' + ($saved.PSObject.Properties.Name -join ', ')
    } else { "No backup at $backup; login entries not restored" }
    return
}

# Build
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (Test-Path $cargo) {
    Push-Location $src
    & $cargo build --release
    if ($LASTEXITCODE -ne 0) { Pop-Location; throw 'cargo build failed' }
    Pop-Location
    # the native bar, next to it
    $barSrc = Join-Path $src '..\aspiq-bar'
    if (Test-Path $barSrc) {
        Push-Location $barSrc
        & $cargo build --release --offline
        if ($LASTEXITCODE -ne 0) { Pop-Location; throw 'cargo build of aspiq-bar failed' }
        Pop-Location
    }
}
$exe = Join-Path $src 'target\release\aspiq-desktop.exe'
if (-not (Test-Path $exe)) { throw "No build at $exe (install Rust: rustup, then run this again)" }

# Install
New-Item -ItemType Directory -Force $dest, $data | Out-Null
Get-Process aspiq-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
$barExe = Join-Path $src '..\aspiq-bar\target\release\aspiq-bar.exe'
if (Test-Path $barExe) {
    # the running bar holds its exe: end it (aspiq-desktop starts the new one)
    Get-Process aspiq-bar -ErrorAction SilentlyContinue | Stop-Process -Force
}
Start-Sleep -Milliseconds 500
Copy-Item $exe (Join-Path $dest 'aspiq-desktop.exe') -Force
if (Test-Path $barExe) { Copy-Item $barExe (Join-Path $dest 'aspiq-bar.exe') -Force }
Copy-Item (Join-Path $src 'aspiq-desktop.ico') (Join-Path $dest 'aspiq-desktop.ico') -Force

# Login entries: save the old ones once, then replace them
$current = Get-ItemProperty $run
$saved = [ordered]@{}
foreach ($name in $old) { if ($current.$name) { $saved[$name] = $current.$name } }
if ($saved.Count -gt 0 -and -not (Test-Path $backup)) { $saved | ConvertTo-Json | Set-Content $backup -Encoding UTF8 }
foreach ($name in $old) { Remove-ItemProperty $run -Name $name -ErrorAction SilentlyContinue }
Set-ItemProperty $run -Name AspiqDesktop -Value ('"' + (Join-Path $dest 'aspiq-desktop.exe') + '"')
if (-not (Test-Path $serialize)) {
    New-Item $serialize -Force | Out-Null
    Set-Content $serializeMark 'install.ps1 created the Serialize key; -Uninstall removes it'
}
Set-ItemProperty $serialize -Name StartupDelayInMSec -Value 0 -Type DWord
Set-ItemProperty $serialize -Name WaitForIdleState -Value 0 -Type DWord

# One click to restart everything: "Aspiq Restart" on the desktop and in the Start menu
$shell = New-Object -ComObject WScript.Shell
foreach ($dir in [Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs')) {
    $lnk = $shell.CreateShortcut((Join-Path $dir 'Aspiq Restart.lnk'))
    $lnk.TargetPath = Join-Path $dest 'aspiq-desktop.exe'
    $lnk.Arguments = '--restart'
    $lnk.IconLocation = Join-Path $dest 'aspiq-desktop.ico'
    $lnk.Description = 'Restart komorebi, whkd and the bar'
    $lnk.Save()
}

# Hand over: stop the old tools, start the new app (it adopts the running komorebi, whkd and YASB)
Stop-OldTools
Start-Process (Join-Path $dest 'aspiq-desktop.exe')
Start-Sleep 3
if (Get-Process aspiq-desktop -ErrorAction SilentlyContinue) { 'aspiq-desktop installed and running. Log: ' + (Join-Path $data 'aspiq-desktop.log') }
else { 'aspiq-desktop did not stay running; see ' + (Join-Path $data 'aspiq-desktop.log') }
