# Terminal look: fastfetch wolf + oh-my-posh prompt (theme: ~/.config/ohmyposh/wolf.omp.json).
# Runs only in an interactive window you opened yourself: skipped for scripts,
# redirected output, and shells started by Claude Code.
$isInteractive = [Environment]::UserInteractive -and -not [Console]::IsOutputRedirected -and
  -not $env:CLAUDECODE -and -not ([Environment]::GetCommandLineArgs() -match '^-(c|command|f|file|noni|noninteractive|enc|encodedcommand)$')

if ($isInteractive) {
  if (Get-Command fastfetch -ErrorAction SilentlyContinue) { fastfetch }
  if (Get-Command oh-my-posh -ErrorAction SilentlyContinue) {
    oh-my-posh init powershell --config "$HOME\.config\ohmyposh\wolf.omp.json" | Invoke-Expression
  }
}
