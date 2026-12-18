# Powerline-style status line for Claude Code (Midnight Purple palette).
# Claude Code pipes session JSON on stdin; we print one ANSI-colored line.
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$raw = [Console]::In.ReadToEnd()
try { $j = $raw | ConvertFrom-Json } catch { $j = $null }

$E   = [char]27
$SEP = [char]0xE0B0   # powerline arrow
function Fg($hex) { $r=[Convert]::ToInt32($hex.Substring(1,2),16); $g=[Convert]::ToInt32($hex.Substring(3,2),16); $b=[Convert]::ToInt32($hex.Substring(5,2),16); "$E[38;2;$r;$g;${b}m" }
function Bg($hex) { $r=[Convert]::ToInt32($hex.Substring(1,2),16); $g=[Convert]::ToInt32($hex.Substring(3,2),16); $b=[Convert]::ToInt32($hex.Substring(5,2),16); "$E[48;2;$r;$g;${b}m" }
$RESET = "$E[0m"
$DARK  = '#1A1626'

$segs = New-Object System.Collections.ArrayList

# model
$model = if ($j -and $j.model.display_name) { $j.model.display_name } else { 'Claude' }
[void]$segs.Add(@('#B48CFF', $DARK, " $([char]0x2726) $model "))

# folder
$dir = if ($j -and $j.workspace.current_dir) { $j.workspace.current_dir } elseif ($j -and $j.cwd) { $j.cwd } else { (Get-Location).Path }
$leaf = Split-Path $dir -Leaf
if (-not $leaf) { $leaf = $dir }
[void]$segs.Add(@('#3A2F55', '#E6E0F5', " $([char]0x25B8) $leaf "))

# git branch (only inside a repo)
$branch = $null
try { $branch = (& git -C $dir rev-parse --abbrev-ref HEAD 2>$null) } catch {}
if ($branch) {
  $dirty = ''
  try { if (& git -C $dir status --porcelain 2>$null | Select-Object -First 1) { $dirty = ' *' } } catch {}
  [void]$segs.Add(@('#7FDBFF', $DARK, " $([char]0x2387) $branch$dirty "))
}

# context window usage
# Same measure as the side panel: input tokens over the full window.
$pct = $null; $tokK = $null
$cw = if ($j) { $j.context_window } else { $null }
if ($cw -and $cw.context_window_size -and $null -ne $cw.total_input_tokens) {
  $pct = [math]::Round(100 * [double]$cw.total_input_tokens / [double]$cw.context_window_size)
  $tokK = "$([math]::Round($cw.total_input_tokens / 1000))k/$([math]::Round($cw.context_window_size / 1000))k"
} elseif ($cw -and $null -ne $cw.used_percentage) { $pct = [math]::Round([double]$cw.used_percentage) }
if ($null -ne $pct) {
  $c = if ($pct -ge 80) { '#FF6B81' } elseif ($pct -ge 50) { '#F5D77A' } else { '#8BE9A8' }
  $filled = [math]::Min(10, [math]::Round($pct / 10))
  $bar = ([string][char]0x2588) * $filled + ([string][char]0x2591) * (10 - $filled)
  $label = if ($tokK) { "$pct% $tokK" } else { "$pct%" }
  [void]$segs.Add(@($c, $DARK, " ctx $bar $label "))
}

# lines changed
if ($j -and $j.cost -and ($j.cost.total_lines_added -or $j.cost.total_lines_removed)) {
  [void]$segs.Add(@('#2A233C', '#E6E0F5', " $(Fg '#8BE9A8')+$($j.cost.total_lines_added) $(Fg '#FF6B81')-$($j.cost.total_lines_removed) "))
}

# clock
[void]$segs.Add(@('#FF7AC8', $DARK, " $(Get-Date -Format 'HH:mm') "))

# render with arrows between segments
$out = ''
for ($i = 0; $i -lt $segs.Count; $i++) {
  $bg = $segs[$i][0]; $fg = $segs[$i][1]; $txt = $segs[$i][2]
  $out += "$(Bg $bg)$(Fg $fg)$txt"
  if ($i -lt $segs.Count - 1) { $out += "$(Bg $segs[$i+1][0])$(Fg $bg)$SEP" }
  else { $out += "$RESET$(Fg $bg)$SEP$RESET" }
}
Write-Output $out
