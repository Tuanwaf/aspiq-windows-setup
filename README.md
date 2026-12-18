# Claude Code & Terminal Config

My Windows setup for Claude Code and Windows Terminal: the **Midnight Purple** theme,
a powerline status bar, and a fastfetch-style **side panel** in Claude Code (wolf
art, system info, Claude usage, prompt ranking). Every terminal opens with the
**wolf fastfetch** and an **oh-my-posh prompt**.

## Quick install (new PC)

1. Install the basics if they aren't there yet:
   - [Windows Terminal](https://aka.ms/terminal). Open it once and close it, so its settings file exists.
   - [Claude Code](https://docs.claude.com/en/docs/claude-code), signed in.
   - Git: `winget install Git.Git`
2. Clone this repo and run the installer from Windows PowerShell:
   ```powershell
   git clone https://github.com/Tuanwaf/claude-code-terminal-config.git
   cd claude-code-terminal-config
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```
3. **Close Windows Terminal completely** and open it again.
4. Start `claude`, make the window wide, and type **`/dash`** once. See *Side panel* below for why.
5. Optional: the **komorebi tiling setup** (same config, hotkeys and 58/42 split, started at logon):
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\komorebi\install-komorebi.ps1
   ```
   Details: [`komorebi/README.md`](komorebi/README.md).

The installer backs up every file it changes as `<file>.backup-<timestamp>`.
Flags: `-SkipWinget` (tools already installed), `-SkipClaude` (terminal only).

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
    "command": "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\Users\\you\\.claude\\statusline.ps1",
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
The wolf art is by tnka, and the fastfetch config is from
[SleepyCatHey/Ultimate-Win11-Setup](https://github.com/SleepyCatHey/Ultimate-Win11-Setup)
(MIT). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
