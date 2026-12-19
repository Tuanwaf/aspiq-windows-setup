# Aspiq Desktop (Rust)

One tray app that replaces the separate login tools of the tiling desktop. It starts komorebi, whkd and YASB,
keeps them healthy, has the taskbar hider built in and keeps workspace-slide running.

| Old tool | Now |
|---|---|
| `KomorebiWatchdog.exe` (Run key) | built in: `src/supervisor.rs` |
| `taskbar-hider.ps1` (Run key) | built in: `src/taskbar.rs` |
| `workspace-slide.ps1` (Run key) | started and restarted by the app: `src/slide.rs` (still the PowerShell/WPF script) |
| `KomorebiControl.exe` window | the tray menu: Restart everything, Restart the bar, Start/Stop tiling |

The elevated `\Komorebi\Restart` and `\Komorebi\Stop` scheduled tasks (KomorebiControl `/restart`, `/stop`) are still
used, so a frozen komorebi is restarted as admin without a UAC prompt.

**At login:** komorebi is launched with focus permission (an invisible window takes focus first, see `src/fg.rs`),
then whkd, then YASB through Explorer once komorebi answers. YASB's log is checked for its bars, and it is relaunched
if they don't show up within 8 s (its first launch after login often hangs). Every 10 s after that the app checks for
a hung YASB (only YASB is restarted) and for komorebi not answering (3 misses run `\Komorebi\Restart`).

**Tray menu:** status, Restart everything, Restart the bar, Start/Stop tiling, workspace switch style (Hyprland slide
or instant), Hide the Windows taskbar, Pause automatic restarts, Open the log, Quit. Quitting leaves komorebi, whkd and
YASB running and shows the taskbar again.

Log: `%LOCALAPPDATA%\AspiqDesktop\aspiq-desktop.log`.

## Build and install

Needs Rust (`rustup`; the GNU toolchain works without Visual Studio). No admin.

    powershell -ExecutionPolicy Bypass -File .\install.ps1

It builds, copies the app to `%LOCALAPPDATA%\Programs\AspiqDesktop`, replaces the `KomorebiWatchdog`, `TaskbarHider`
and `WorkspaceSlide` Run keys with one `AspiqDesktop` key (the old values are saved to
`%LOCALAPPDATA%\AspiqDesktop\run-keys-backup.json`), stops the old tools and starts the app. To go back:

    powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall

To try it next to the old tools without it changing anything: `aspiq-desktop.exe --dry-run` (checks and logs only).

# Aspiq Bar (`../aspiq-bar`, prototype)

The yasbelestia frame redrawn natively with Direct2D, to replace YASB later. So far: the frame with its smoothed inner
corners in the wallpaper's colours (read from YASB's `themes/matugen.qml`), komorebi's workspaces and focused window
live through komorebi's subscriber pipe, the clock and date, and placeholder status icons. It doesn't dock yet, so it
can't clash with YASB:

    aspiq-bar.exe                 preview window (the whole screen, scaled down, live)
    aspiq-bar.exe --shot out.png  render one frame at full size to a PNG
