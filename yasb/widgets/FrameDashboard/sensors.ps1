# The CPU's and the GPU's temperature, clock, voltage and power for the dashboard, from LibreHardwareMonitor's library
# (https://github.com/LibreHardwareMonitor/LibreHardwareMonitor, MPL 2.0), on Intel and AMD processors and NVIDIA,
# AMD and Intel graphics. The processor's sensors need the PawnIO driver (https://pawnio.eu), which only opens for
# administrators, so -Install downloads the library's release (pinned, checked by its SHA256), copies it and this
# script to %ProgramFiles%\yasbelestia, where only administrators can change them, and registers a task that runs it as
# SYSTEM from startup. It then writes sensors.json there every two seconds, for the dashboard to read. No server, no
# port: only that file. -Uninstall removes the task and the folder.
param([switch]$Install, [switch]$Uninstall)

$ErrorActionPreference = 'Stop'
$taskName = 'yasbelestia sensors'
# Earlier versions read only Ryzen's temperature, under this task
$oldTaskName = 'yasbelestia CPU temperature'
$dir = Join-Path $env:ProgramFiles 'yasbelestia'
$libraryUrl = 'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases/download/v0.9.6/LibreHardwareMonitor.zip'
$librarySha256 = '086D9F1B5A99E643EDC2CFAAAC16051685B551E4C5AC0B32A57C58C0E529C001'
$pawnio = Join-Path $env:ProgramFiles 'PawnIO\PawnIOLib.dll'

if ($Install -or $Uninstall) {
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
    if (-not $admin) {
        $flag = if ($Install) { '-Install' } else { '-Uninstall' }
        Start-Process powershell.exe -Verb RunAs -Wait -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" $flag"
        return
    }
    foreach ($name in $taskName, $oldTaskName) {
        Stop-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
        Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
    }
    Start-Sleep -Seconds 1
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    if ($Uninstall) { return }

    if (-not (Test-Path $pawnio)) { throw "PawnIO isn't installed: $pawnio is missing (https://pawnio.eu)" }
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $zip = Join-Path $env:TEMP 'yasbelestia-lhm.zip'
    Invoke-WebRequest -Uri $libraryUrl -OutFile $zip -UseBasicParsing
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $librarySha256) {
        Remove-Item -LiteralPath $zip
        throw "LibreHardwareMonitor's download doesn't match its SHA256"
    }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        # The library and the libraries it needs, at the archive's root; not the app
        foreach ($entry in $archive.Entries | Where-Object { $_.FullName -notmatch '[/\\]' -and $_.Name -like '*.dll' }) {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $dir $entry.Name), $true)
        }
    } finally { $archive.Dispose() }
    Remove-Item -LiteralPath $zip
    Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $dir 'sensors.ps1') -Force

    $action = New-ScheduledTaskAction -Execute 'powershell.exe' `
        -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $dir 'sensors.ps1')`""
    $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 `
        -RestartInterval (New-TimeSpan -Minutes 1) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
    $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger (New-ScheduledTaskTrigger -AtStartup) `
        -Settings $settings -Principal $principal | Out-Null
    Start-ScheduledTask -TaskName $taskName
    return
}

# The task has no window, so why it stopped goes to sensors.log beside this script
trap { "$(Get-Date -Format s) $_" | Out-File -LiteralPath (Join-Path $PSScriptRoot 'sensors.log') -Append -Encoding utf8; break }

[Reflection.Assembly]::LoadFrom((Join-Path $PSScriptRoot 'LibreHardwareMonitorLib.dll')) | Out-Null
$computer = New-Object LibreHardwareMonitor.Hardware.Computer
$computer.IsCpuEnabled = $true
$computer.IsGpuEnabled = $true
$computer.Open()

# The first sensor of this type whose name is one of these, in order of preference, as LibreHardwareMonitor names
# them for each maker; else the first whose name matches the last pattern
function Pick($hardware, [string]$type, [string[]]$names, [string]$fallback) {
    $sensors = @($hardware.Sensors | Where-Object { $_.SensorType -eq $type -and $null -ne $_.Value -and $_.Value -gt 0 })
    foreach ($name in $names) {
        $sensor = $sensors | Where-Object Name -eq $name | Select-Object -First 1
        if ($sensor) { return [math]::Round([double]$sensor.Value, 3) }
    }
    if ($fallback) {
        $sensor = $sensors | Where-Object Name -match $fallback | Select-Object -First 1
        if ($sensor) { return [math]::Round([double]$sensor.Value, 3) }
    }
    return $null
}

$out = Join-Path $PSScriptRoot 'sensors.json'
while ($true) {
    $cpu = $computer.Hardware | Where-Object HardwareType -eq 'Cpu' | Select-Object -First 1
    # A card of its own before the one in the processor
    $gpu = @('GpuNvidia', 'GpuAmd', 'GpuIntel' | ForEach-Object { $type = $_; $computer.Hardware | Where-Object HardwareType -eq $type }) |
        Select-Object -First 1
    $reading = [ordered]@{ time = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }
    if ($cpu) {
        $cpu.Update()
        $reading.cpu = [ordered]@{
            name = $cpu.Name
            temp = Pick $cpu 'Temperature' 'Core (Tctl/Tdie)', 'CPU Package', 'Core (Tdie)', 'Core (Tctl)', 'Package', 'Core Average' 'Core|CPU'
            clock = Pick $cpu 'Clock' 'Cores (Average)', 'Core #1' 'Core'
            voltage = Pick $cpu 'Voltage' 'Core (SVI2 TFN)', 'Core (SVI3 TFN)', 'CPU Core', 'Vcore', 'Core #1 VID' 'Core'
            power = Pick $cpu 'Power' 'Package', 'CPU Package' 'Package'
        }
    }
    if ($gpu) {
        $gpu.Update()
        $reading.gpu = [ordered]@{
            name = $gpu.Name
            temp = Pick $gpu 'Temperature' 'GPU Core', 'GPU Hot Spot' 'GPU'
            clock = Pick $gpu 'Clock' 'GPU Core' 'Core'
            voltage = Pick $gpu 'Voltage' 'GPU Core Voltage', 'GPU Core' 'Core'
            power = Pick $gpu 'Power' 'GPU Package', 'GPU Power', 'GPU Core' 'GPU'
        }
    }
    [IO.File]::WriteAllText($out, ($reading | ConvertTo-Json -Compress))
    Start-Sleep -Seconds 2
}
