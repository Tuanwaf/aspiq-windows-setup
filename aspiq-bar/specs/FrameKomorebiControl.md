# FrameKomorebiControl — reimplementation spec

Source: `C:\Users\Aspiq\.config\yasb\widgets\FrameKomorebiControl\FrameKomorebiControl.qml` (747 lines) and
`whkdrc.js` (whkdrc parser, copied from amnweb's "WHKD Hotkeys" addon). Theme: `themes\matugen.qml`.

## 1. Purpose and placement

* A small live drawing of the **active komorebi workspace's layout** (one rounded tile per window, max 4), tinted by
  komorebi's state: `accent` while running, `warning` while paused, `critical` while stopped.
* Hovering it opens the bar's shared popout panel (Popout.qml) with: komorebi name/version, state + layout name, a
  layout picker, Start/Stop/Reload/Pause buttons, a "Workspace switch" instant/slide toggle, and a collapsible,
  filterable list of whkd hotkeys read from `whkdrc`.
* Bar: `frame-left` (edge `left`, thickness 48, primary screen). Slot: **top**, first widget (order: FrameKomorebiControl,
  FrameKomorebi, FrameTaskbar).
* Bar geometry context (from YASB `BarBase.qml`/`WidgetSlot.qml` + `frame.qml`): vertical bar → `topPadding = 12`,
  `leftPadding = rightPadding = 0`, `spacing = 14` (frame.qml overrides BarBase's 12). Every widget's box is the full
  bar width (48 px) × `ceil(implicitHeight)`. So this widget is the box `x 0..48, y 12..38` of the left bar.

## 2. Bar visual

### Widget box
* `implicitWidth = installed ? icon.implicitWidth (18) : 0`; `implicitHeight = installed ? 18 + 8 = 26 : 0`;
  `visible = installed`.
* `installed = running || version !== ""` — i.e. hidden (takes no room, no spacing) until komorebi is connected **or**
  `komorebic --version` has answered with any non-empty first line.
* The icon is `anchors.centerIn: parent` → in the 48×26 box the 18×18 icon sits at x = 15, y = 4.

### LayoutIcon (reused at 3 sizes: 18 bar, 28 popout header, 20 picker)
Parameters: `size` (default `iconSize` = 18), `shape` (array of tiles), `filled` (int), `tint` (color).
* `gap = max(1.5, size * 0.1)` → 1.8 @18, 2.8 @28, 2.0 @20.
* Always **4** tile rectangles (`maxTiles = 4`), index 0..3. For tile `i` with `area = shape[i]` (`[x, y, w, h]` in a
  unit square) or null:
  * `x = (area ? area[0] : 0.5) * size + gap/2`, `y = (area ? area[1] : 0.5) * size + gap/2`
  * `width = area ? max(1, area[2]*size - gap) : 0`, `height = area ? max(1, area[3]*size - gap) : 0`
  * `radius = max(1.5, size * 0.12)` → 2.16 @18, 3.36 @28, 2.4 @20
  * `color = tint`
  * `opacity = !area ? 0 : (i < filled ? 1 : 0.3)`
* Animations (per tile, retargeted on every change):
  * x, y, width, height: 380 ms, cubic-bezier **(0.42, 1.67, 0.21, 0.9)** — overshoots (y1 = 1.67), so tiles bounce
    past their target and can briefly exceed the 18 px square / go below 1 px.
  * opacity: 200 ms, Qt default easing (Linear).
  * color: 200 ms, linear ColorAnimation.
  * Tiles without an area collapse toward the centre point (0.5*size + gap/2) while fading out.

### What the bar icon shows
* `activeWorkspace` = first workspace of this bar's monitor with `active == true` (komorebi's focused workspace on
  that monitor), or null.
* `windowCount = activeWorkspace?.windowCount ?? 0`.
* `layoutTiles = tiles(activeWorkspace?.layout ?? "BSP", max(3, min(4, windowCount)), activeWorkspace?.monocle ?? false, activeWorkspace?.tile ?? true)`
  → always 3 or 4 tiles drawn so the shape is recognisable.
* `filled = windowCount` → tiles beyond the real window count are drawn at opacity 0.3 (e.g. empty workspace: 3 faint
  tiles; 1 window: 1 solid + 2 faint).
* `tint = stateColor`:
  * not connected → `critical` (`#ffb4ab`)
  * `paused` → `warning` (`#eccf79`)
  * else → `accent`

### tiles(layout, count, monocle, tiling) — port exactly
```
if monocle            -> [[0,0,1,1]]
if !tiling            -> [[0,0,0.62,0.62],[0.38,0.38,0.62,0.62]]          (floating: two overlapping squares)
strip(x,y,w,h,n,across) = n slices of the rect, side by side if across else stacked
"Columns","Scrolling" -> strip(0,0,1,1,count,true)
"Rows"                -> strip(0,0,1,1,count,false)
"VerticalStack"       -> [[0,0,0.5,1], ...strip(0.5,0,0.5,1,count-1,false)]
"RightMainVerticalStack" -> [[0.5,0,0.5,1], ...strip(0,0,0.5,1,count-1,false)]
"HorizontalStack"     -> [[0,0,1,0.5], ...strip(0,0.5,1,0.5,count-1,true)]
"UltrawideVerticalStack" -> count==2 ? strip(0,0,1,1,2,true)
                          : [[0.25,0,0.5,1],[0,0,0.25,1], ...strip(0.75,0,0.25,1,count-2,false)]
"Grid"                -> cols = ceil(sqrt(count)), rows = ceil(count/cols);
                         tile i = [(i%cols)/cols, floor(i/cols)/rows, 1/cols, 1/rows]
default (BSP, and any unknown/custom name):
   area=[0,0,1,1]; for i in 0..count-1:
     last -> push(area)
     i even -> push left half;  area = right half
     i odd  -> push top half;   area = bottom half
```
BSP 3 → `[0,0,.5,1] [.5,0,.5,.5] [.5,.5,.5,.5]`; BSP 4 → `[0,0,.5,1] [.5,0,.5,.5] [.5,.5,.25,.5] [.75,.5,.25,.5]`.

### Interaction in the bar
* **Hover** → frame's HoverHandler sets `popout.hoveredWidget` → panel opens (see §3).
* No click, right-click, scroll or keyboard handling on the bar icon itself. Right-click is swallowed by the slot's
  Loader (`ContextMenu.onRequested: {}`), so the bar's context menu does **not** open over it.
* No hover visual on the bar icon.

## 3. Popout panel

### Container (owned by Popout.qml — summary only, another spec covers it)
Opens immediately on hover (no open delay); closes 80 ms (`closeDelay`) after the pointer is off the widget, the
panel (+16 px `hoverMargin`) and the bar beside the panel. Panel `padding` 16, outer `cornerRadius` 24, `fillet` 18,
grow/move 500 ms cubic-bezier(0.38, 1.21, 0.22, 1), contents fade-in 300 ms (0.34, 0.88, 0.34, 1), fade-out 200 ms
(0.34, 0.8, 0.34, 1), spring squash/stretch while moving (stiffness 200, damping 16). Panel color = bar color
(`background`). The panel's size = contents' implicit size + 2×16, and it re-animates when the contents' implicit size
changes (e.g. when the hotkeys section opens).
**Focus:** the widget exposes `takesFocus`. While it's `true` (hotkeys section open) the panel window is created
without `WS_EX_NOACTIVATE` / `Qt.WindowDoesNotAcceptFocus` and is activated so the filter field gets keystrokes.

The popout content is **created fresh each time the panel opens** (it's a `Component`), so `hotkeys.open` resets to
closed, and `komorebic --version` is re-run (`Component.onCompleted: versionCheck.run()`).

### Fonts
`popupFont.family` = theme popup font = **Rubik** (variable font installed at
`%LOCALAPPDATA%\Microsoft\Windows\Fonts\Rubik-VariableFont_wght.ttf`). Icon font = **Material Symbols Rounded**
(weight 400). Icons are written as ligature names in QML; DirectWrite applies `liga` by default, so drawing the name
string with that font works, or use codepoints:
`bolt` U+EA0B, `swipe` U+E9EC, `expand_less` U+E5CE, `expand_more` U+E5CF (all verified present in the installed font).

### Layout (ColumnLayout, `spacing: 10`), top to bottom

Content width = widest child: picker grid 5×34 + 4×4 = **186**, button grid 2×92 + 6 = **190**, switch 190 →
**190 px** while hotkeys are closed; **340 px** while open (`Layout.preferredWidth: 340` on the hotkeys column).
Panel depth (across the bar) therefore 222 → 372 px. Children with `Layout.fillWidth` stretch to it.

1. **Header row** (RowLayout, spacing 10)
   * LayoutIcon `size: 28` (active workspace shape / state tint, same as bar).
   * Column (spacing 0):
     * `"komorebi"` — 15 px, weight 600, `text`.
     * `version || "Version unknown"` — 11 px, weight 400, `textSecondary`. `version` is the **first line, trimmed, of
       `komorebic --version` stdout**, e.g. `komorebic 0.1.41` (includes the `komorebic ` prefix).
2. **State line** — `stateText + (activeWorkspace ? " · " + activeWorkspace.layout : "")`, e.g. `Running · BSP`,
   `Paused · Grid`, `Stopped`. 12 px, weight 600, color = `stateColor` (accent / warning / critical). `·` is U+00B7.
3. **Layout picker** — GridLayout, `Layout.alignment: AlignHCenter`, `visible: running`, `columns: 5`,
   `columnSpacing: 4`, `rowSpacing: 4`. 9 entries in this order:
   `BSP, VerticalStack, RightMainVerticalStack, HorizontalStack, UltrawideVerticalStack, Columns, Rows, Grid, Scrolling`
   → row 1: 5 cells, row 2: 4 cells (left aligned within the 186 px grid). Grid size 186 × 72.
   Each cell: 34×34 rect, radius 10.
   * `current = activeWorkspace.layout === name && !activeWorkspace.monocle`
   * background: current → `accent` @ alpha **0.18**; else hovered → `controlHover`; else transparent. (No animation.)
   * centered LayoutIcon `size: 20`, `shape: tiles(name, 3, false, true)`, `filled: 3`, tint: current → `accent`
     (`runningColor`, always accent even when paused), else `textSecondary`.
   * Cursor: pointing hand on hover (all cells, including current).
   * Click (left, only when **not** current): `komorebic change-layout <kebab>` where kebab =
     `name.replace(/([a-z])([A-Z])/g, "$1-$2").toLowerCase()` → `bsp`, `vertical-stack`,
     `right-main-vertical-stack`, `horizontal-stack`, `ultrawide-vertical-stack`, `columns`, `rows`, `grid`, `scrolling`.
4. **Button grid** — GridLayout `columns: 2`, `columnSpacing: 6`, `rowSpacing: 6`. Four buttons in order:
   | label | args | enabled when |
   |---|---|---|
   | `Start` | `startArgs` = `["start", ...companions]` | `!running` |
   | `Stop` | `stopArgs` = `["stop", ...companions]` | `running` |
   | `Reload` | (special: `restart()`) | `running` |
   | `Pause` / `Resume` (Resume when `paused`) | `["toggle-pause"]` | `running` |
   Each: `fillWidth`, implicit 92×30 (actual width (contentWidth − 6)/2 = 92 closed, 167 when hotkeys open), radius 8,
   border 1 px `controlBorder`.
   * `usable = enabled && !command.running` (one shared process object: while **any** Start/Stop/Reload/Pause/layout
     command is still running, all four buttons are disabled).
   * fill: !usable → transparent; pressed → `controlPressed`; hovered → `controlHover`; else `control`.
   * opacity: usable 1, else **0.45** (applies to border and label too).
   * label centered, 12 px, weight 400, `text`.
   * hover/press handlers and pointing-hand cursor only when usable.
   * Click: `komorebic <args...>` or, for Reload, `restart()` (below).
5. **Workspace switch** (ColumnLayout, fillWidth, spacing 6, `visible: slideInstalled` =
   file `~/.config/workspace-slide/workspace-slide.ps1` exists — it does on this machine).
   * Caption `"Workspace switch"` — 12 px, weight 600, `textSecondary`.
   * Segmented toggle: rect fillWidth (190 / 340), implicit 190×32, radius 9, fill `control`, border 1 `controlBorder`.
     * Choices: index 0 `{style:"instant", label:"Instant", icon:"bolt"}`, index 1 `{style:"slide", label:"Hyprland", icon:"swipe"}`.
     * `chosen = switchStyle === "instant" ? 0 : 1`.
     * Selection pill: `x = 3 + chosen * (W - 6)/2`, `y = 3`, `w = (W - 6)/2`, `h = 32 - 6 = 26`, radius 7, fill
       `accent` @ **0.22**, border 1 px `accent` @ **0.45**. `x` animates 260 ms **OutCubic**.
     * Two option cells (each `(W-6)/2 × 26`, inside 3 px margins), each a centered row (spacing 5): icon (Material
       Symbols 15 px) + label (12 px; weight 600 if current else 400). Both colored `text` if current else
       `textSecondary` (instant switch, no color animation).
     * Non-current option: pointing-hand cursor, click → `setSwitchStyle(style)`.
6. **whkd hotkeys** (ColumnLayout `hotkeys`, fillWidth, spacing 8, `visible: whkdInstalled` = whkdrc exists).
   * Header row (RowLayout, spacing 6), whole row hoverable (pointing-hand) and clickable (toggles `open`):
     * `"whkd hotkeys"` fillWidth, 12 px weight 600; icon `expand_less` (open) / `expand_more` (closed), 18 px icon
       font. Both `text` when header hovered, else `textSecondary`.
   * When `open` becomes true: `takesFocus = true`; re-read whkdrc (`\r\n` → `\n`) and parse; then (next event loop
     turn) focus the filter field. When false: `takesFocus = false`. On panel destruction: `takesFocus = false`.
   * Problem line (visible when open and parse found a problem): 11 px, wrap, color `warning`. Text by kind:
     * `shell`: `whkd won't start without a .shell line.`
     * `none`: `whkd won't start without a hotkey for every app.`
     * `key`: `whkd has no key named "<key>", on line <n>.`
     * `line`: `whkd ignores everything from line <n> on.`
   * Filter field (visible when open): rect fillWidth × 30, radius 8, fill `text` @ **0.07**. Single-line text input
     inset 10 px left/right, vertically centered, clipped, 12 px, `text` color, selection color `accent`. Placeholder
     `Filter by key, command or category` at x 10, 12 px, `textTertiary`, shown while empty.
     **Esc**: if text empty → close the hotkeys section; else clear the text.
   * List (visible when open): fillWidth, height = `min(contentHeight, 360)`, clipped, item spacing 2, scrolls with
     wheel/drag, no overscroll (`StopAtBounds`). Rows:
     * Category title row: height 28; text bottom-anchored with 3 px bottom margin, left-aligned, 11 px weight 600,
       color `accent`.
     * Hotkey row: height 24, RowLayout spacing 8, vertically centered:
       * Keycaps (Row spacing 3): each `w = max(20, textWidth + 10)`, `h = 20`, radius 5, fill `text` @ 0.09,
         border 1 px `text` @ 0.14, label centered 11 px `text`.
       * Description: fillWidth, plain text, elide right, 11 px, `textSecondary`.
   * Empty text (open and no rows): `No hotkeys in whkdrc` if the file has no hotkeys, else `No hotkey matches`;
     11 px `textTertiary`.
   * Buttons row (visible when open, RowLayout spacing 6), two buttons fillWidth × 28, radius 8, fill `controlHover`
     when hovered else `control`, border 1 `controlBorder`, label 12 px `text`, pointing hand. No pressed state.
     * `Edit whkdrc` → start `notepad.exe <whkdPath>` (detached).
     * `Restart whkd` → `powershell.exe -NoProfile -WindowStyle Hidden -Command "Stop-Process -Name whkd -Force -ErrorAction SilentlyContinue; Start-Process whkd -WindowStyle Hidden"`.

### Hotkey rows (port `hotkeyRows(filter)` exactly)
```
words = filter.toLowerCase().split(/\s+/) minus empty
section = -1
for hotkey in file.hotkeys:
   comment = commentOf(lines[hotkey.start]) with leading "\s*#\s*" removed      // trailing "# ..." on the hotkey line
   what = comment || hotkey.commands.map(c => (c.app ? c.app + ": " : "") + c.command).join(" · ")
   title = file.sections[hotkey.section]
   haystack = [title, what, ...hotkey.keys, ...hotkey.keys.map(keyLabel)].join(" ").toLowerCase()
   skip unless every word is a substring of haystack
   if hotkey.section != section && title != "": push {title}
   section = hotkey.section
   push {keys: keys.map(keyLabel), what}
```
`keyLabel(key)`: `name = keyName(key)` (lower-case, strip leading `vk_` repeats, aliases control→ctrl, menu→alt,
lwin→win, lcontrol→lctrl, rcontrol→rctrl, lmenu→lalt, rmenu→ralt); then label table:
`escape→Esc, capital→Caps, prior→PgUp, next→PgDn, snapshot→PrtSc, return→Enter, back→Backspace, oem_1→;, oem_2→/,
oem_3→`, oem_4→[, oem_5→\, oem_6→], oem_7→', oem_102→\, oem_plus→+, oem_minus→-, oem_comma→, , oem_period→.,
left→←, up→↑, right→→, down→↓`; otherwise single char → upper-case; else capitalise first letter and `_`→space
(`alt`→`Alt`, `shift`→`Shift`, `f5`→`F5`, `media_next_track`→`Media next track`).

### whkdrc parse (port `whkdrc.js parse()` — key points)
* Lines split on `\r?\n`. Blank lines skipped.
* Comment line (`#...`): stripped of `#`/whitespace at both ends. If currently inside a commented-out `[` block, it
  ends when the stripped comment starts with `]`. Else if it matches the HOTKEY regex
  `^\s*(\w+(?:\s*\+\s*\w+)*)\s*([:\[])\s*(.*)$` and all keys are known → it's a disabled hotkey (if it opened `[`,
  enter commented-block mode). Otherwise it's a **section title**: strip `-=*~` and spaces at both ends; non-empty
  replaces the pending title.
* Before the first hotkey: `.shell X`, `.pause K`, `.pause_hook X` directives (value has trailing `#...` comment
  removed); a directive clears the pending title.
* Hotkey line `keys : command` (command ends at first `#`). App-block `keys [` followed by lines
  `App Name : command` (`Default` → app "") until a line starting with `]`; app blocks only valid before any
  non-block hotkey. A malformed hotkey/empty command → problem `line` and stop parsing. Unknown key name → problem
  `key` (first only). Pending title becomes a new section when the next hotkey is added; hotkeys before any title are
  in section 0 (title "").
* After parsing: shell not in `pwsh|powershell|cmd` → problem `shell` (overrides others); else no non-block hotkey →
  problem `none`.
* Known key names: the virtual-key table at the top of whkdrc.js (letters a–z, digits 0–9, numpad0–9, f1–f24, and
  the named keys listed there).

### Reload (`restart()`)
```
powershell.exe -NoProfile -NonInteractive -Command
  "komorebic stop --whkd; $i = 0; while ((Get-Process komorebi -ErrorAction SilentlyContinue) -and $i++ -lt 50) { Start-Sleep -Milliseconds 200 }; komorebic start --whkd"
```
(`--whkd` comes from `companions`; with other settings it can be any of `--whkd --masir --bar`, in the
`komorebiWith` order.) Waits up to 50 × 200 ms = 10 s for the old komorebi process to exit. The comment explains:
`komorebic reload-configuration` only reloads the legacy ahk/ps1 config, not komorebi.json.

## 4. Interactions — complete list

| where | input | action |
|---|---|---|
| bar icon | hover | open shared panel with this widget's contents |
| bar icon | right-click | nothing (bar menu suppressed) |
| picker cell (not current) | left click | `komorebic change-layout <kebab>` |
| Start / Stop / Pause-Resume | left click (when usable) | `komorebic start --whkd` / `komorebic stop --whkd` / `komorebic toggle-pause` |
| Reload | left click (when usable) | PowerShell restart script above |
| switch option (not current) | left click | write `instant` or `slide` to `~/.config/workspace-slide/style` |
| hotkeys header | left click | toggle hotkeys section (+ focus filter, panel takes focus) |
| filter field | typing | live filter |
| filter field | Esc | clear text, or close section if already empty |
| hotkey list | wheel/drag | scroll (max 360 px tall) |
| Edit whkdrc | left click | `notepad.exe C:\Users\Aspiq\.config\whkdrc` |
| Restart whkd | left click | hidden PowerShell `Stop-Process -Name whkd -Force ...; Start-Process whkd -WindowStyle Hidden` |

All processes are spawned without a console window (YASB `Process` uses `CREATE_NO_WINDOW`; equivalent in Rust:
`std::process::Command` + `creation_flags(0x08000000)`). `komorebic` is resolved via PATH.

## 5. Data sources

### komorebi state (`KomorebiWorkspacesModel`, YASB `core/services/komorebi/*`)
How YASB does it (from the compiled `client.pyc`, `event_listener.pyc`, `workspaces.pyc`):
* One shared feed for all widgets. A `QThread` creates a **named pipe server** `\\.\pipe\yasbc-<uuid>` (message mode,
  overlapped, `PIPE_ACCESS_DUPLEX | PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE`), then runs
  `komorebic subscribe-pipe <pipe name without \\.\pipe\>`; komorebi connects and writes one JSON message per event:
  `{"event": {...}, "state": {...}}`. Messages larger than the buffer arrive in chunks (`ERROR_MORE_DATA`) — append until
  complete.
* Before listening it runs `komorebic state` (JSON, with a timeout). If komorebi isn't running it logs
  "Komorebi is not running, YASB connects once it starts" and retries every **2 s**. On `ERROR_BROKEN_PIPE` (komorebi
  exits) → `connected = false`, then wait for komorebi again and re-subscribe.
* Exposed: `connected` (subscribed), `paused` (= `state.is_paused`), `monitorIndex`, `floatOverride`, `workspaces`.
* Monitor matching: the bar's `screenName` → komorebi monitor (via screen handle). On this machine komorebi monitor 0
  has `name: "DISPLAY1"` (matches `MONITORINFOEXW.szDevice` `\\.\DISPLAY1` minus the prefix), `device: "VSC2E3F"`.
* Each workspace map (for this monitor, in komorebi order): `index`, `name`, `active` (index ==
  `monitor.workspaces.focused`), `populated`, `windowCount` (unique hwnds over containers' windows + monocle container
  + maximized window + floating windows), `layout` (string: `state.layout.Default`, e.g. `"BSP"`; custom layouts —
  ambiguous, probably the custom name/"Custom"), `layer` (`"Tiling"`/`"Floating"`), `tile` (bool, `workspace.tile`),
  `monocle` (`monocle_container != null`), `maximized`, `icons`.

Real `komorebic state` shape on this machine (komorebic 0.1.41):
`monitors.elements[i].{name, device, device_id, workspaces:{elements[], focused}}`;
workspace keys `name, containers{elements[{id, locked, windows{elements[{hwnd,title,exe,class,rect}]}}]},
monocle_container, maximized_window, floating_windows, layout {"Default":"BSP"}, tile, layer, ...`; top-level
`is_paused`. Workspaces currently: I, II, III, IV (BSP), V (Grid).

**Rust suggestion:** same mechanism — `CreateNamedPipeW` (message mode, overlapped, in-buffer ≥ 64 KiB, loop on
`ERROR_MORE_DATA`), spawn `komorebic subscribe-pipe aspiq-bar-<pid>` (hidden), `ConnectNamedPipe`, read messages,
`serde_json` only the fields above. Poll `komorebic state` / retry every 2 s while komorebi is down (or check the
process with `CreateToolhelp32Snapshot` for `komorebi.exe`). Recompute `paused`, active workspace, layout,
windowCount, monocle, tile on each message. Note the existing `src\komorebi.rs` in this project already exists —
extend it rather than duplicating.

### komorebic version
`komorebic --version` (hidden), stdout first line trimmed → `komorebic 0.1.41`. Run at widget creation and each
time the popout opens.

### whkdrc
Path: `%WHKD_CONFIG_HOME%\whkdrc` if that env var is set (non-empty), else `~\.config\whkdrc`
(`C:\Users\Aspiq\.config\whkdrc` here, starts with `.shell powershell`). `whkdInstalled` = file exists (evaluated once
at widget creation in QML — `FileStore.exists` is not reactive). Read on every open of the hotkeys section.

### workspace-slide style
`slidePath = ~/.config/workspace-slide/style`; contents trimmed: `instant` or anything else (default `slide` when
missing/empty). Currently contains `slide`. `slideInstalled` = `~/.config/workspace-slide/workspace-slide.ps1` exists.
Read once when the widget is created (QML property initialiser; not re-read later — only changed via the toggle).

## 6. Config / persisted settings

* Read: `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` → `komorebiWith` (array; only
  `whkd`, `masir`, `bar` are used, each becomes `--name`). Current value `["whkd"]`. A Rust port can hard-code
  `--whkd` or read its own config.
* Read/write: `~/.config/workspace-slide/style` (plain text, written without newline: `instant` / `slide`).
  `setSwitchStyle` only updates the UI if the write succeeded.
* Read: whkdrc (never written by this widget; the parser's save functions are unused here).

## 7. Edge cases / gotchas

* `stateColor` drives every tint: when paused, the bar icon and the header icon turn warning-yellow but the picker's
  current-cell highlight and the switch pill stay **accent** (`runningColor` is the raw accent, not stateColor).
* Picker hidden while stopped; buttons still shown (only Start usable).
* `command.running` disables all four buttons during any komorebic call (including change-layout clicks) — e.g. the
  whole Reload (up to ~10 s+) greys them out.
* The bar icon draws at least 3 tiles even with 0–2 windows; with > 4 windows only 4 tiles (all solid).
* `windowCount` includes floating windows, so a workspace with 1 tiled + 1 floating window draws 2 solid tiles in the
  tiling shape (ambiguous whether intended).
* `change-layout` acts on komorebi's **focused** workspace (focused monitor), which may differ from the active
  workspace of this bar's monitor on multi-monitor setups.
* Version text keeps the `komorebic ` prefix.
* Widget is completely hidden (0 height, so no 14 px gap either) until komorebi is running or komorebic responds.
* Panel width jumps 190 → 340 when hotkeys open; button widths follow (fillWidth).
* Keyboard focus: the panel must become a focusable, activated window only while hotkeys are open; otherwise it must
  not steal focus (WS_EX_NOACTIVATE).
* `ListView` model is recomputed on every keystroke; rows are a flat list mixing titles (28 px) and hotkeys (24 px).
* Text sizes: Rubik line height = 1.185 em (ascent 0.935) → 11 px ≈ 13.0, 12 px ≈ 14.2, 15 px ≈ 17.8 px tall
  (Qt may round ascent/descent to whole pixels; calibrate against a YASB screenshot).
* Current resolved theme colors (matugen seed `#93b7dd`; regenerated with the wallpaper, so compute at runtime):
  `accent`/`text` ≈ `#DEE5ED`, `textSecondary` = that @0.78, `textTertiary` @0.58, `background` ≈ `#204165`,
  `control` ≈ `#1A3451` (bg/1.25 in HSV value), `controlHover` ≈ `#1D3A5A` (/1.12), `controlPressed` ≈ `#14293F`
  (/1.6), `controlBorder` = text @0.12, `warning #eccf79`, `critical #ffb4ab`.
