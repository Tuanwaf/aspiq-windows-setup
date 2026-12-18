# komorebi (tiling window manager)

The exact komorebi setup from the main PC: komorebi 0.1.41 + whkd 0.2.10, white
borders, 5 workspaces, and the keyboard shortcuts in `whkdrc`.

| File | Goes to |
| --- | --- |
| `komorebi.json` | `%USERPROFILE%\komorebi.json` |
| `applications.json` | `%USERPROFILE%\applications.json` (app rules; `komorebic fetch-asc` downloads the latest) |
| `whkdrc` | `%USERPROFILE%\.config\whkdrc` (hotkeys) |

## Install

```powershell
powershell -ExecutionPolicy Bypass -File .\komorebi\install-komorebi.ps1
```

It asks for admin, then:
1. installs komorebi and whkd with winget
2. copies the three files above, backing up any existing ones
3. registers a logon task `\Komorebi\Start` that runs
   `komorebic-no-console.exe start --whkd` with highest privileges, so it can also
   tile admin windows
4. runs `komorebic check` and starts komorebi

The main PC uses a small custom launcher, KomorebiControl, with a start/stop window.
It isn't in this repo because there's no source for it. The logon task does the same
startup job. To stop or restart by hand:

```powershell
komorebic stop --whkd
komorebic start --whkd
```

## Workspaces

| # | Name | Layout |
| --- | --- | --- |
| alt+1 | I | BSP, **58/42 split** |
| alt+2 | II | BSP, **58/42 split** |
| alt+3 | III | BSP, **58/42 split** |
| alt+4 | IV | BSP, **58/42 split** |
| alt+5 | V | Grid |

### Why workspaces I–IV are 58/42
With two windows side by side, 50/50 leaves Claude Code just under the 110 columns
it needs to dock the side panel. 58/42 fixes that. The window that is already open
gets the 58% side, so open Claude Code first. To change it:

```json
{ "name": "I", "layout": "BSP", "layout_options": { "column_ratios": [0.58] } }
```

Use a single value. `[0.58, null, null, null, null]` is rejected
("invalid type: null, expected f32"). Reload with `komorebic reload-configuration`
or alt+shift+o.

## Main shortcuts (whkdrc)
- **alt + arrows / h j k l**: focus · **alt+shift + h j k l**: move · **alt+shift+enter**: promote
- **alt + - / +**: resize width · **alt+shift + - / +**: resize height
- **alt + 1..5**: workspace · **alt+shift + 1..5**: send window to a workspace
- **alt+t**: float · **alt+shift+f**: monocle · **alt+x / y**: flip layout · **alt+p**: pause
- **alt+q**: close · **alt+m**: minimize · **alt+i**: shortcut cheat sheet
- **alt+c**: Terminal · **alt+b**: Brave · **alt+a**: Explorer
- **alt+o**: reload whkd · **alt+shift+o**: reload komorebi
