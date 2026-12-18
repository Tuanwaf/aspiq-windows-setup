# Colours YASB (and tacky-borders) from the current Windows wallpaper with matugen.
# FrameWallpaperSync runs it when the wallpaper changes, and the guide's settings and the launcher when a new Material You
# scheme or mode is picked; each passes -Scheme and -Mode, which the theme's settings keep.
# FrameWallpapers passes -Image, the picked wallpaper's preview, to recolour at once instead of waiting the ~6 s
# Wallpaper Engine takes to update Windows' wallpaper (which then recolours again from the real picture).
param([string]$Scheme = 'scheme-smart', [string]$Mode = 'dark', [string]$Image)

$s = $Scheme
$m = $Mode

$wallpaper = if ($Image) { $Image } else { (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper }
if (-not $wallpaper) { Write-Error 'No wallpaper set'; exit 1 }

# matugen from the PATH, or where `cargo install matugen` puts it
$matugen = (Get-Command matugen -ErrorAction SilentlyContinue).Source
if (-not $matugen) { $matugen = Join-Path $env:USERPROFILE '.cargo\bin\matugen.exe' }

# Customised: with the default scheme-smart, pick the scheme from the wallpaper instead. A colourful wallpaper gets
# scheme-fidelity, which keeps its deep, rich colour for the frame; a grey or black one (no real hue, where fidelity
# would invent a blue) gets scheme-monochrome, which the template turns into a dark neutral frame.
if ($s -eq 'scheme-smart') {
    $probe = & $matugen image $wallpaper -t scheme-smart -m $m --source-color-index 0 --dry-run --json hex 2>$null | ConvertFrom-Json
    $hex = [string]$probe.colors.primary_container.$m.color
    $isGrey = $true
    if ($hex -match '^#[0-9a-fA-F]{6}$') {
        $r = [Convert]::ToInt32($hex.Substring(1, 2), 16) / 255; $g = [Convert]::ToInt32($hex.Substring(3, 2), 16) / 255; $b = [Convert]::ToInt32($hex.Substring(5, 2), 16) / 255
        $max = [Math]::Max($r, [Math]::Max($g, $b)); $min = [Math]::Min($r, [Math]::Min($g, $b)); $l = ($max + $min) / 2
        $sat = if ($max -eq $min) { 0 } else { ($max - $min) / (1 - [Math]::Abs(2 * $l - 1)) }
        $isGrey = $sat -lt 0.08
    }
    $s = if ($isGrey) { 'scheme-monochrome' } else { 'scheme-fidelity' }
}
# config.toml names YASB's config folder {yasb}; matugen gets a copy with the real folder
$yasb = if ($env:YASB_CONFIG_HOME) { $env:YASB_CONFIG_HOME } else { Join-Path $env:USERPROFILE '.config\yasb' }
$config = Join-Path $env:TEMP 'yasbelestia-matugen.toml'
[IO.File]::WriteAllText($config, [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'config.toml')).Replace('{yasb}', $yasb.Replace('\', '/')))
& $matugen image $wallpaper -c $config -m $m -t $s --source-color-index 0
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# tacky-borders: only its colour lines are rewritten, and it reloads the file by itself (watch_config_changes)
$tackyConfig = Join-Path $env:USERPROFILE '.config\tacky-borders\config.yaml'
$tackyColors = Join-Path $PSScriptRoot 'tacky-colors.txt'
if ((Test-Path -LiteralPath $tackyConfig) -and (Test-Path -LiteralPath $tackyColors)) {
    $c = @{}
    Get-Content -LiteralPath $tackyColors | ForEach-Object { $k, $v = $_ -split '=', 2; if ($v) { $c[$k.Trim()] = $v.Trim() } }
    $old = [IO.File]::ReadAllText($tackyConfig)
    $new = $old -replace '(?m)(^  active_color:\s*\r?\n\s*colors: )\[[^\]]*\]', "`${1}[`"$($c.active)`", `"$($c.active)`"]"
    $new = $new -replace '(?m)(^  inactive_color:\s*\r?\n\s*colors: )\[[^\]]*\]', "`${1}[`"$($c.inactive)`", `"$($c.inactive)`"]"
    $new = $new -replace '(stack_color: )"[^"]*"', "`${1}`"$($c.stack)`""
    $new = $new -replace '(monocle_color: )"[^"]*"', "`${1}`"$($c.monocle)`""
    $new = $new -replace '(floating_color: )"[^"]*"', "`${1}`"$($c.floating)`""
    if ($new -ne $old) { [IO.File]::WriteAllText($tackyConfig, $new) }
}

# komorebi's borders: the same colours, saved in komorebi.json's border_colours and applied to the running komorebi
$komorebiConfig = if ($env:KOMOREBI_CONFIG_HOME) { Join-Path $env:KOMOREBI_CONFIG_HOME 'komorebi.json' } else { Join-Path $env:USERPROFILE 'komorebi.json' }
if ((Test-Path -LiteralPath $tackyColors) -and (Test-Path -LiteralPath $komorebiConfig)) {
    $c = @{}
    Get-Content -LiteralPath $tackyColors | ForEach-Object { $k, $v = $_ -split '=', 2; if ($v) { $c[$k.Trim()] = $v.Trim() } }
    $kinds = [ordered]@{ single = $c.active; stack = $c.stack; monocle = $c.monocle; floating = $c.floating; unfocused = $c.inactive }
    $old = [IO.File]::ReadAllText($komorebiConfig)
    $new = $old
    foreach ($kind in $kinds.Keys) { $new = $new -replace "(`"$kind`"\s*:\s*)`"#[0-9a-fA-F]{6}`"", "`${1}`"$($kinds[$kind])`"" }
    if ($new -ne $old) { [IO.File]::WriteAllText($komorebiConfig, $new) }
    if (Get-Process komorebi -ErrorAction SilentlyContinue) {
        foreach ($kind in $kinds.Keys) {
            $hex = $kinds[$kind].TrimStart('#')
            komorebic border-colour -w $kind ([Convert]::ToInt32($hex.Substring(0, 2), 16)) ([Convert]::ToInt32($hex.Substring(2, 2), 16)) ([Convert]::ToInt32($hex.Substring(4, 2), 16)) | Out-Null
        }
    }
}

# Your own extra targets, if any: local.ps1 next to this script gets matugen, the picture and the scheme
$local = Join-Path $PSScriptRoot 'local.ps1'
if (Test-Path -LiteralPath $local) {
    & $local -Matugen $matugen -Wallpaper $wallpaper -Mode $m -Scheme $s -Preview:([bool]$Image)
}
"$s $m"
