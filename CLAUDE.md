# Setting this up on a new PC (instructions for Claude)

The user wants this machine to look and work like their main PC. Do this:

1. **Check the basics:** Windows Terminal installed and opened at least once (its
   `settings.json` exists), and `winget` available. Look at the existing files the
   installer touches, so you know what will be backed up.
2. **Run the installer** from this folder:
   `powershell -ExecutionPolicy Bypass -File .\install.ps1`.
   Every changed file gets a `.backup-<timestamp>` copy. Use `-SkipWinget` if
   fastfetch and oh-my-posh are already installed. Report any step that fails,
   with its output.
3. **Verify:**
   - `claude plugin validate $HOME\.claude\mods\my-theme` passes.
   - `claude plugin list` shows `my-theme` loaded from `~/.claude/mods/my-theme`.
   - `fastfetch` prints the wolf. Use the full exe path, because PATH is stale until a new shell.
   - `oh-my-posh print primary --config $HOME\.config\ohmyposh\wolf.omp.json --shell pwsh --plain` renders the prompt.
4. **Tell the user** to do the parts only they can:
   - Close Windows Terminal completely and reopen it.
   - In Claude Code, with the window 110+ columns wide, type `/dash` once.
5. **Tiling desktop:** ask whether they want it on this PC too (komorebi, the YASB frame,
   workspace-slide, taskbar-hider, KomorebiControl). If yes, run
   `powershell -ExecutionPolicy Bypass -File .\install-desktop.ps1`.
   It opens a UAC prompt the user must approve. Then check `komorebic check`,
   `Get-ScheduledTask -TaskPath '\Komorebi\'` (Start, Stop, Restart), that `yasb.exe` runs
   unelevated and that the `KomorebiWatchdog` value is in the HKCU Run key, and tell them to sign out and back in once.
   If Brave isn't at `C:\Program Files\BraveSoftware\...`, fix the alt+b line in
   `~/.config/whkdrc`.

## Things to know
- The machine's username differs from the main PC. The installer builds every path
  from `$HOME`. Never hardcode `C:\Users\<name>`.
- Windows PowerShell 5.1 needs `install.ps1` saved as **UTF-8 with BOM**, or the
  ❮ ❯ ✦ characters break. Keep the BOM if you edit it.
- The fonts are deliberately unchanged (Cascadia Code 12). The side panel only
  docks at 110+ columns, and the komorebi 58/42 split was sized for this font.
- The side panel mod lives in `claude/mods/my-theme`. Edit the copy in
  `~/.claude/mods/my-theme` to change this machine, and copy changes back here to
  keep the repo current.
- The YASB config in `yasb/` is a customised copy of yasbelestia. Edit `~/.config/yasb` on
  the main PC and copy changes back here. `themes/matugen.qml` is regenerated from the
  wallpaper, so its committed copy is only a starting point.
