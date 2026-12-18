# The file of a pinned app, from its taskbar id: "path:<exe>", or "aumid:<app id>" through its pin's shortcut, or the
# install folder of a Store app. -Action reveal shows it in Explorer; copy puts its path on the clipboard.
param(
    [Parameter(Mandatory)] [string]$Id,
    [ValidateSet("reveal", "copy")] [string]$Action = "reveal"
)
$ErrorActionPreference = "SilentlyContinue"

$path = ""
if ($Id -like "path:*") {
    $path = $Id.Substring(5)
} elseif ($Id -like "aumid:*") {
    $aumid = $Id.Substring(6)
    $pins = Get-Content -Raw "$env:LOCALAPPDATA\YASB\services\taskbar\pins.json" | ConvertFrom-Json
    $shortcut = $pins.pinned_apps.$Id.shortcut_path
    if ($shortcut -and (Test-Path $shortcut)) {
        $target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
        $path = if ($target -and (Test-Path $target)) { $target } else { $shortcut }
    } elseif ($aumid -match '^([^!]+)!') {
        # A Store app: its family name comes before the "!"
        $package = Get-AppxPackage | Where-Object { $_.PackageFamilyName -eq $Matches[1] } | Select-Object -First 1
        $path = $package.InstallLocation
    }
}
if (-not $path) { exit 1 }

if ($Action -eq "copy") {
    Set-Clipboard -Value $path
} elseif (Test-Path $path -PathType Container) {
    Start-Process explorer.exe -ArgumentList "`"$path`""
} else {
    Start-Process explorer.exe -ArgumentList "/select,`"$path`""
}
