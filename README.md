# Aspiq's Windows Setup

My complete Windows desktop in one repo: a **tiling desktop** (komorebi, with a YASB
frame of panels around the screen and sliding workspaces) and a **Claude Code +
Windows Terminal** setup (the Midnight Purple theme, a powerline status bar, and a
fastfetch-style side panel in Claude Code). Clone it on a new PC, run two
installers, and it looks and works the same.

## What's inside

| Folder | What it is |
| --- | --- |
| `windows-terminal/`, `fastfetch/`, `oh-my-posh/`, `powershell/` | Midnight Purple terminal theme, the wolf fastfetch, the prompt |
| `claude/` | Claude Code's status line and the `my-theme` mod (colours + side panel) |
| `komorebi/` | komorebi tiling config, app rules and whkd hotkeys |
| `yasb/` | YASB config: my customised copy of [yasbelestia](https://github.com/AshbornXS/yasbelestia) (frame, panels, launcher, dashboard, wallpaper colours) |
| `yasb-settings/` | the frame's settings (clock, units, colour scheme, hotkeys) |
| `tools/workspace-slide/` | Hyprland-style sliding animation for Alt+1..5 workspace switches |
| `tools/taskbar-hider/` | keeps the Windows taskbar hidden; a lone Win key opens the launcher |
| `tools/KomorebiControl/` | small app + admin tasks that start, stop and restart komorebi, whkd and YASB together, plus a watchdog that restarts them when komorebi freezes |
| `aspiq-desktop/` | Rust tray app that starts komorebi, whkd, workspace-slide and the bar at login and keeps them healthy (`install.ps1`; replaces the separate login tools) |
| `aspiq-bar/` | native Rust bar replacing YASB: the yasbelestia frame, workspaces, taskbar, tray, dashboard (with a GitHub contributions year), launcher, notifications and more |
| `install.ps1` | installs the terminal + Claude Code part |
| `install-desktop.ps1` | installs the whole tiling desktop |

## Quick install (new PC)

1. Install the basics if they aren't there yet:
   - [Windows Terminal](https://aka.ms/terminal). Open it once and close it, so its settings file exists.
   - [Claude Code](https://docs.claude.com/en/docs/claude-code), signed in.
   - Git: `winget install Git.Git`
2. Clone this repo and run the terminal installer from Windows PowerShell:
   ```powershell
   git clone https://github.com/Tuanwaf/aspiq-windows-setup.git
   cd aspiq-windows-setup
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```
3. **Close Windows Terminal completely** and open it again.
4. Start `claude`, make the window wide, and type **`/dash`** once. See *Side panel* below for why.
5. The **tiling desktop** (komorebi + YASB frame + sliding workspaces + KomorebiControl):
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install-desktop.ps1
   ```
   It asks for admin once, then sign out and back in. On the first start YASB opens the
   theme's welcome guide, which installs its fonts and turns on taskbar auto-hide.
   Details: [`komorebi/README.md`](komorebi/README.md) and [`yasb/README.md`](yasb/README.md).

The installers back up every file they change as `<file>.backup-<timestamp>`.
Flags: `-SkipWinget` (tools already installed), `-SkipClaude` (`install.ps1`: terminal only).

### Desktop requirements and notes
- **YASB 3.0** (alpha), installed by the script with winget (`AmN.yasb`) and **pinned**, so
  `winget upgrade --all` skips it and a new alpha can't break the frame. Update it on purpose with
  `winget upgrade AmN.yasb --force`; `winget pin remove AmN.yasb` undoes the pin.
- **matugen** gives the frame colours from your wallpaper. There's no Windows download, so
  the script installs it only if `cargo` (Rust) is there; without it the frame keeps its saved colours.
- **Alt+1..5** go through workspace-slide. Without it running, put those lines back in `~/.config/whkdrc`.
- **Alt+B** opens Brave from `C:\Program Files\BraveSoftware\...`; change it in `whkdrc` if needed.

---

## What's in here, and where it goes (manual steps)

| Repo file | Goes to | What it does |
| --- | --- | --- |
| `windows-terminal/midnight-purple.json` | merged into Windows Terminal `settings.json` | color scheme + defaults (Cascadia Code 12, padding 12, 92% acrylic, bar cursor) |
| `fastfetch/config.jsonc`, `fastfetch/ascii.txt` | `~/.config/fastfetch/` | the wolf + system info at startup |
| `oh-my-posh/wolf.omp.json` | `~/.config/ohmyposh/` | the prompt |
| `powershell/profile.ps1` | `Documents\WindowsPowerShell\profile.ps1` | runs fastfetch + the prompt in PowerShell windows |
| `claude/statusline.ps1` | `~/.claude/statusline.ps1` | Claude Code's powerline status bar |
| `claude/mods/my-theme/` | `~/.claude/mods/my-theme/` | Claude Code mod: theme colors, colored prompts, framed code blocks, side panel |
| `komorebi/komorebi.json`, `applications.json` | `%USERPROFILE%\` | komorebi tiling config + app rules |
| `komorebi/whkdrc` | `%USERPROFILE%\.config\whkdrc` | komorebi hotkeys |

### 1. Windows Terminal
- Add the `scheme` object from `windows-terminal/midnight-purple.json` to `"schemes"`.
- Copy its `defaults` into `"profiles" → "defaults"`.
- **Command Prompt** profile: set `commandline` to `%SystemRoot%\System32\cmd.exe /k fastfetch`, so cmd shows the wolf too.
- Optional admin profiles: copy the PowerShell or cmd profile and add `"elevate": true`.

### 2. fastfetch (wolf)
```powershell
winget install Fastfetch-cli.Fastfetch
```
Copy both files to `%USERPROFILE%\.config\fastfetch\`. In `config.jsonc`, replace
`__HOME__` with your home folder using forward slashes, e.g. `C:/Users/you`.

### 3. oh-my-posh prompt
```powershell
winget install JanDeDobbeleer.OhMyPosh --scope user
```
Copy `wolf.omp.json` to `%USERPROFILE%\.config\ohmyposh\`. The prompt looks like this:
```
❮ you on Friday at 7:57 PM                          0ms ❯ MEM: 29% (9/31GB)
❯ 🗁  C:\Users\you ✦
```
`✦` is purple when the last command worked and red when it failed. Inside a git
repo, the branch shows before it.

### 4. PowerShell profile
```powershell
Set-ExecutionPolicy RemoteSigned -Scope CurrentUser   # Windows blocks profile scripts by default
```
Copy `powershell/profile.ps1` to `Documents\WindowsPowerShell\profile.ps1` (the
same file covers admin windows). It only runs in windows you open yourself, not in
scripts or in shells Claude Code starts.

### 5. Command Prompt
cmd can't run oh-my-posh without extra tools, so it gets a matching colored prompt
through the user `PROMPT` environment variable. See `install.ps1` step 6 for the
exact value.

### 6. Claude Code
In `~/.claude/settings.json`:
```json
{
  "theme": "dark-ansi",
  "statusLine": {
    "type": "command",
    "command": "powershell -NoProfile -ExecutionPolicy Bypass -File C:/Users/you/.claude/statusline.ps1",
    "padding": 0
  },
  "env": { "CLAUDE_CODE_PLUGIN_DIRS": "C:\\Users\\you\\.claude\\mods\\my-theme" }
}
```
- `dark-ansi` makes Claude Code use the terminal's Midnight Purple colors.
- `CLAUDE_CODE_PLUGIN_DIRS` loads the mod in every session. Check it with `claude plugin list`, which should show `my-theme` as loaded.

### Side panel notes
- It docks on the right when the window is **110+ columns** and hides when narrower.
- Type **`/dash`** once on a new PC. Until you do, Claude Code waits for 144 columns before showing it by itself. If you ever close the panel with **✕**, type `/dash` again.
- **Prompts Usage Ranking** is per session. Click a card to jump to that prompt.
- Width is 47 columns (`PANE_COLUMNS` in `claude/mods/my-theme/hooks/dashboard.tsx`).

## Credits
The YASB frame is based on [AshbornXS/yasbelestia](https://github.com/AshbornXS/yasbelestia) (MIT).
The wolf art is by tnka, and the fastfetch config is from
[SleepyCatHey/Ultimate-Win11-Setup](https://github.com/SleepyCatHey/Ultimate-Win11-Setup)
(MIT). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
