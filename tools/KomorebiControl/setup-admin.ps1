param([string]$User)
$ErrorActionPreference = 'Stop'
Start-Transcript "$PSScriptRoot\setup.log" -Force
try {
    # Program Files: only admins can modify what the admin tasks run
    $dir = 'C:\Program Files\KomorebiControl'
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item "$PSScriptRoot\KomorebiControl.exe" "$dir\KomorebiControl.exe" -Force
    $exe = "$dir\KomorebiControl.exe"

    $principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Highest
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 4 -MultipleInstances IgnoreNew

    # No logon trigger: KomorebiWatchdog (HKCU Run) starts komorebi at logon, because processes started by
    # Task Scheduler may not take focus and komorebi exits with "failed call to AllowSetForegroundWindow"
    foreach ($name in 'Start', 'Stop', 'Restart') {
        Register-ScheduledTask -TaskPath '\Komorebi\' -TaskName $name -Principal $principal -Settings $settings `
            -Action (New-ScheduledTaskAction -Execute $exe -Argument "/$($name.ToLower())") -Force | Out-Null
    }

    $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:ProgramData\Microsoft\Windows\Start Menu\Programs\Komorebi Control.lnk")
    $lnk.TargetPath = $exe
    $lnk.Save()
    'SETUP-OK'
} catch {
    "SETUP-FAILED: $_"
    exit 1
} finally {
    Stop-Transcript
}
