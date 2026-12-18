<#
  Installs the Claude Code + terminal setup from this repo on a Windows PC.
  Run from the repo folder in Windows PowerShell:

    powershell -ExecutionPolicy Bypass -File .\install.ps1

  Every file it changes is backed up first as <file>.backup-<timestamp>.
  Options:
    -SkipWinget   don't install fastfetch / oh-my-posh (already installed)
    -SkipClaude   only set up the terminal, not Claude Code
#>
param([switch]$SkipWinget, [switch]$SkipClaude)
$ErrorActionPreference = 'Stop'
$repo  = $PSScriptRoot
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$utf8  = New-Object Text.UTF8Encoding $false

function Write-Step($t) { Write-Host "`n==> $t" -ForegroundColor Magenta }
function Backup-File($p) { if (Test-Path $p) { Copy-Item $p "$p.backup-$stamp" -Force; Write-Host "    backup: $p.backup-$stamp" -ForegroundColor DarkGray } }
function Save-Text($p, $t) { New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null; [IO.File]::WriteAllText($p, $t, $utf8) }
function Set-Prop($o, $name, $value) { $o | Add-Member -NotePropertyName $name -NotePropertyValue $value -Force }
function Read-Json($p) {
  $raw = [IO.File]::ReadAllText($p)
  try { return $raw | ConvertFrom-Json }
  catch { return (($raw -split "`n" | Where-Object { $_ -notmatch '^\s*//' }) -join "`n") | ConvertFrom-Json }
}

# 1. Tools ---------------------------------------------------------------
if (-not $SkipWinget) {
  Write-Step 'Installing fastfetch and oh-my-posh (winget)'
  winget install --id Fastfetch-cli.Fastfetch -e --accept-source-agreements --accept-package-agreements --disable-interactivity
  winget install --id JanDeDobbeleer.OhMyPosh -e --scope user --accept-source-agreements --accept-package-agreements --disable-interactivity
}

# 2. Let the PowerShell profile run (this user only) ---------------------
Write-Step 'Execution policy: RemoteSigned for the current user'
try { Set-ExecutionPolicy RemoteSigned -Scope CurrentUser -Force -ErrorAction Stop } catch { Write-Host "    $($_.Exception.Message)" -ForegroundColor DarkGray }

# 3. fastfetch (wolf) ----------------------------------------------------
Write-Step 'fastfetch config + wolf art -> ~/.config/fastfetch'
$ff = Join-Path $HOME '.config\fastfetch'
New-Item -ItemType Directory -Force $ff | Out-Null
Copy-Item "$repo\fastfetch\ascii.txt" "$ff\ascii.txt" -Force
Backup-File "$ff\config.jsonc"
$cfg = [IO.File]::ReadAllText("$repo\fastfetch\config.jsonc").Replace('__HOME__', ($HOME -replace '\\', '/'))
Save-Text "$ff\config.jsonc" $cfg

# 4. oh-my-posh prompt ---------------------------------------------------
Write-Step 'oh-my-posh theme -> ~/.config/ohmyposh/wolf.omp.json'
$omp = Join-Path $HOME '.config\ohmyposh\wolf.omp.json'
Backup-File $omp
New-Item -ItemType Directory -Force (Split-Path $omp) | Out-Null
Copy-Item "$repo\oh-my-posh\wolf.omp.json" $omp -Force

# 5. PowerShell profile (normal + admin windows) -------------------------
Write-Step 'PowerShell profile (Windows PowerShell 5.1, and PowerShell 7 if you use it)'
$docs = [Environment]::GetFolderPath('MyDocuments')
foreach ($p in "$docs\WindowsPowerShell\profile.ps1", "$docs\PowerShell\profile.ps1") {
  Backup-File $p
  New-Item -ItemType Directory -Force (Split-Path $p) | Out-Null
  Copy-Item "$repo\powershell\profile.ps1" $p -Force
  Write-Host "    $p"
}

# 6. Command Prompt prompt -----------------------------------------------
Write-Step 'Command Prompt: colored prompt (user PROMPT variable)'
$prompt = '$_$E[38;2;203;166;247m❮ $E[38;2;245;194;231m' + $env:USERNAME +
  '$E[38;2;205;214;244m on $E[38;2;137;180;250m$D$E[38;2;205;214;244m at $E[38;2;137;220;235m$T$_$E[38;2;245;194;231m❯ $E[38;2;137;220;235m$P$E[38;2;203;166;247m ✦$E[0m '
[Environment]::SetEnvironmentVariable('PROMPT', $prompt, 'User')

# 7. Windows Terminal ----------------------------------------------------
Write-Step 'Windows Terminal: Midnight Purple, wolf in cmd, admin profiles'
$wtPaths = @(
  "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json",
  "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe\LocalState\settings.json",
  "$env:LOCALAPPDATA\Microsoft\Windows Terminal\settings.json"
) | Where-Object { Test-Path $_ }
if (-not $wtPaths) {
  Write-Host '    Windows Terminal settings not found: open Windows Terminal once, close it, and run this script again.' -ForegroundColor Yellow
} else {
  $look = Get-Content "$repo\windows-terminal\midnight-purple.json" -Raw | ConvertFrom-Json
  foreach ($wt in $wtPaths) {
    Backup-File $wt
    $j = Read-Json $wt
    $schemes = @($j.schemes | Where-Object { $_ -and $_.name -ne $look.scheme.name }) + $look.scheme
    Set-Prop $j 'schemes' $schemes
    if (-not $j.profiles.defaults) { Set-Prop $j.profiles 'defaults' ([pscustomobject]@{}) }
    foreach ($k in $look.defaults.PSObject.Properties) { Set-Prop $j.profiles.defaults $k.Name $k.Value }
    $list = @($j.profiles.list | Where-Object { $_.name -notmatch '\(Admin\)$' })
    $cmd = $list | Where-Object { $_.guid -eq '{0caa0dad-35be-5f56-a8ff-afceeeaa6101}' }
    if ($cmd) { Set-Prop $cmd 'commandline' '%SystemRoot%\System32\cmd.exe /k fastfetch' }
    $list += [pscustomobject]@{ guid = '{3f1c9d2a-7b4e-4c55-9a61-2d8e0b7f1a01}'; name = 'Windows PowerShell (Admin)'; commandline = '%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe'; elevate = $true; hidden = $false; icon = 'ms-appx:///ProfileIcons/{61c54bbd-c2c6-5271-96e7-009a87ff44bf}.png' }
    $list += [pscustomobject]@{ guid = '{3f1c9d2a-7b4e-4c55-9a61-2d8e0b7f1a02}'; name = 'Command Prompt (Admin)'; commandline = '%SystemRoot%\System32\cmd.exe /k fastfetch'; elevate = $true; hidden = $false; icon = 'ms-appx:///ProfileIcons/{0caa0dad-35be-5f56-a8ff-afceeeaa6101}.png' }
    Set-Prop $j.profiles 'list' $list
    Save-Text $wt ($j | ConvertTo-Json -Depth 20)
    Write-Host "    $wt"
  }
}

# 8. Claude Code ---------------------------------------------------------
if (-not $SkipClaude) {
  Write-Step 'Claude Code: status line, dark-ansi theme, my-theme mod (side panel)'
  $claude = Join-Path $HOME '.claude'
  New-Item -ItemType Directory -Force $claude | Out-Null
  Copy-Item "$repo\claude\statusline.ps1" "$claude\statusline.ps1" -Force
  $mod = Join-Path $claude 'mods\my-theme'
  New-Item -ItemType Directory -Force $mod | Out-Null
  Copy-Item "$repo\claude\mods\my-theme\*" $mod -Recurse -Force

  $sp = "$claude\settings.json"
  Backup-File $sp
  $s = if (Test-Path $sp) { Read-Json $sp } else { [pscustomobject]@{} }
  Set-Prop $s 'theme' 'dark-ansi'
  Set-Prop $s 'statusLine' ([pscustomobject]@{ type = 'command'; command = "powershell -NoProfile -ExecutionPolicy Bypass -File $($claude -replace '\\','/')/statusline.ps1"; padding = 0 })
  if (-not $s.env) { Set-Prop $s 'env' ([pscustomobject]@{}) }
  Set-Prop $s.env 'CLAUDE_CODE_PLUGIN_DIRS' $mod
  Save-Text $sp ($s | ConvertTo-Json -Depth 20)
  Write-Host "    $sp"
}

Write-Host "`nDone." -ForegroundColor Green
Write-Host 'Next: close Windows Terminal completely and open it again.'
Write-Host 'In Claude Code, type /dash once (window wide) so the side panel comes back at 110 columns.'
Write-Host 'Optional: komorebi 58/42 split, see komorebi\README.md.'
