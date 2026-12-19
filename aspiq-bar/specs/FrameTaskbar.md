# FrameTaskbar — reimplementation spec

Sources: `~/.config/yasb/widgets/FrameTaskbar/FrameTaskbar.qml`, `AppInfo.qml` (right-click panel),
`layouts/Popout.qml` (shared panel), `layouts/frame.qml` (hover routing), `widgets/FrameWelcome/ThemeSettings.qml`.
YASB backend: `Yasb.TaskbarApps` / `Yasb.WindowThumbnail` (Python, `lib/library.zip` → `core/services/taskbar/*`).
The string dumps of those `.pyc` files are in the scratchpad; they hold docstrings and constants but no full logic, so
anything about backend *behaviour* below is inferred from them and marked as such.

---

## 1. Purpose and placement

- A taskbar: pinned apps plus the open windows **of this screen**, one icon per *app* (windows grouped by app id),
  on every komorebi workspace (cloaked windows stay listed: `onlyVisible: false`).
- Bar: `frame-left` (edge `left`, thickness 48, vertical). Slot **top**, third widget, after `FrameKomorebiControl`
  and `FrameKomorebi`. Slot spacing between widgets is `14` (frame.qml `spacing: 14`); bar padding `12`.
- **Only shown when** `ThemeSettings.taskbar === true` **and** there is at least one app (`shown: on && apps.apps.length > 0`).
  When hidden, `implicitWidth/Height = 0` and `visible = false` (the slot then has no gap for it? — YASB's WidgetSlot
  Column still adds the 14 px spacing around a Loader that is `visible`; the Loader stays visible (status Ready) while
  the item inside is invisible with 0 height, so **a 0-height item still gets the 14 px spacing**. Ambiguous; verify
  visually with `taskbar:false`). Currently `settings.json` has `"taskbar": true`.

## 2. Visual layout on the bar

Widget item: the slot gives its Loader `width = bar.width - 2*padding = 48 - 24 = 24`; height = `implicitHeight`.
Inside, a `Flow` is `anchors.centerIn` the item, `flow: TopToBottom` (vertical bar), `spacing: 8`. So the 26 px
buttons overhang the 24 px item by 1 px each side and are centered on the bar's centre line (bar x 11..37).

Per app button (`AbstractButton`, FluentWinUI3 style falls back to Basic, padding 0):

| Property | Value |
|---|---|
| Button size | `itemSize` **26 × 26** |
| Gap between buttons | `spacing` **8** (step = 34) |
| Icon | app icon image, **16 × 16** (`iconSize`), centred, `sourceSize 16×16`, smooth, async load |
| Background | Rectangle filling button, `radius 8` |
| Background colour | flashing → `accent` @ alpha **0.35**; else hovered → `hoverColor` = `text` @ alpha **0.1**; else transparent |
| Background colour animation | `ColorAnimation` **192 ms** (`animationDuration 320 * 0.6`), bezier `[0.2, 0, 0, 1]` |
| Press | background AND icon `scale: 0.85` while left button held (`leftTap.pressed`); `NumberAnimation 140 ms` bezier `[0.2, 0, 0, 1]`; scale origin = centre |
| Cursor | pointing hand |
| Total widget height | `n*26 + (n-1)*8` |

Running indicator ("dot"), a child of the content item (coordinates relative to the 26×26 button):

| Property | Value |
|---|---|
| Size (vertical bar) | width **4**, height **12** if app active (any of its windows is foreground) else **4** |
| Radius | **2** |
| Position, left edge | `x = -7` (i.e. 7 px left of the button → bar x ≈ 4..8), `y = (26 - height)/2` |
| (other edges, for completeness) | right: `x = width + 3`; top: `y = -7`; bottom: `y = height + 3`; horizontal bars swap w/h |
| Colour | active → `accent`; else `textSecondary` (`text` @ 0.78) |
| Opacity | 1 if app has ≥1 window, else 0 (pinned, not running) |
| Animations | width/height `200 ms OutCubic`; opacity `160 ms` linear |

Theme tokens (matugen.qml; current seed `#93b7dd` gives roughly): `text` ≈ `#dee5ed`, `accent` = same as `text`,
`textSecondary` = text @0.78, `background` (bar & panel fill) ≈ `#204165`. These are regenerated from the wallpaper —
derive them from the theme module, don't hardcode.

Fonts: `popupFont` = Rubik (variable, `Rubik-VariableFont_wght.ttf`) 12 px; `iconFont` = "Material Symbols Rounded"
16 px, weight 400, no variable axes set (default FILL 0, GRAD 0, opsz 24). Glyphs are written as **ligature names**
(`"close"` etc.); DirectWrite applies the font's `liga` by default, so drawing the literal string in that font
renders the icon. Codepoints, if you prefer: `close` U+E5CD, `keep` U+E6AA, `keep_off` U+E6F9, `folder_open` U+E2C8,
`folder` U+E2C7, `dangerous` U+E99A, `open_in_new` U+E89E, `visibility_off` U+E8F5, `terminal` U+EB8E,
`arrow_outward` U+F8CE, `delete` (Symbols: U+E92E; legacy Icons: U+E872 — verify). Codepoints are from memory of
Google's codepoints list: **prefer ligature rendering**.

### Order of icons
`apps.apps` order from `TaskbarApps._publish`: pinned apps in `pinned_order` (pins.json) first, then unpinned apps
with windows, grouped by app id in window-tracking order (dict insertion order: startup `EnumWindows` order, then
creation order). The unpinned order is **inferred**, not confirmed.

## 3. The popout (hover panel)

Every button is a "popout part" (`popoutParts` lists all Flow children with `popout`). The frame's `HoverHandler`
finds the part under the pointer and the bar's shared **Popout** (Popout.qml, specced separately) opens beside it
immediately on hover (no open delay), centred along the bar on the button
(`start = clamp(center - length/2, fillet 18, barLength - length - 18)`), panel padding **16**, fill = bar colour,
fillet 18, corner radius 24, enter = `reveal` 0→1 **500 ms** bezier `[0.38, 1.21, 0.22, 1]` (overshoots), content
fade-in 300 ms `[0.34, 0.88, 0.34, 1]`, fade-out 200 ms `[0.34, 0.8, 0.34, 1]`; moving between icons slides/resizes
the panel with the spring squash; closes **80 ms** after the pointer leaves widget + panel (+16 px hover margin) and
the bar beside the panel. A press beside the panel closes it. Panel window does **not** take focus.

The taskbar button does **not** define `keepOpen`, so nothing holds the panel open.

### 3a. Normal content (button.info == false) — `ColumnLayout spacing 10`

**Pinned app, no windows** (`windows.length === 0`):
1. Row, spacing 10: app icon **24×24**; name text `Rubik 14 px weight 600`, colour `text`, elide right, max width
   `previewWidth - 34 = 246`.
2. Text `"Pinned · click to start"`, `Rubik 12 px`, colour `textSecondary`.

**App with windows**: one entry per window, at most `maxPreviews = 4` (`windows.slice(0, 4)`), each a
`ColumnLayout spacing 6`:
1. Header row, width **280** (`previewWidth`), spacing 8:
   - window icon **16×16** (window's own icon, else the app's);
   - title, fills, elide right, `Rubik 12 px`, weight **600 & colour `text`** if that window is active, else
     **400 & `textSecondary`**;
   - close button: circle **22×22**, radius 11, fill `text` @ **0.18** hovered / **0.08** normal; glyph `close`
     Material Symbols 16 px, colour `text` hovered / `textSecondary` normal; pointing hand. Click → close window.
2. Live thumbnail (`WindowThumbnail`, DWM): `aspect = srcW/srcH` (fallback 16/9);
   `width = min(280, 180 * aspect)`, `height = width / aspect` (so max 280 wide, max 180 tall), centred
   horizontally. Hidden (and `hwnd = 0`, thumbnail unregistered) when the window is **minimized** → only the header
   row shows. Pointing hand; click → focus that window.

Panel depth = content width + 32 = **312** px (content width is 280 from the rows).

### 3b. Right-click content (button.info == true) — AppInfo.qml

Right-click on a button toggles `button.info`; the panel content swaps in place (the panel resizes with its
spring/curves). `info` resets to false when the popout component is destroyed (panel closes or moves to another
widget). AppInfo is only instantiated while `info` is true (it starts a PowerShell query on creation).

`AppInfo` root: `ColumnLayout spacing 10`, every section `preferredWidth 280` (`panelWidth`).

1. **Header** row, spacing 10: icon **32×32** (`app.icon`); column spacing 2:
   - name: `jump.name || app.name || name || program`, `Rubik 14 / 600`, `text`, elide right;
   - `program + (pinned ? " · pinned" : "")`, `Rubik 12`, `textSecondary`, elide right. `program` = first window's
     process name (e.g. `brave.exe`) — empty for a pinned app with no windows.
2. **Stat tiles** row, spacing 6: three equal tiles (`fillWidth`, `preferredWidth 1` → each
   `(280 - 12)/3 ≈ 89.3`), height **48**, radius **10**, fill `text` @ **0.06**; centred column spacing 1:
   value `Rubik 14 / 600 text`, label `Rubik 10 textSecondary`.
   - Memory: `size(stats.memory)` else `"–"` (en dash). `size(b)`: `b >= 1073741824 → (b/2^30).toFixed(1)+" GB"`,
     else `round(b/2^20)+" MB"`.
   - Processes: `stats.count` else `"–"`.
   - Windows: `windows.length`.
3. **Started / File grid** (visible if either is non-empty), 2 columns, columnSpacing 12, rowSpacing 4,
   leftMargin 4: labels `"Started"`, `"File"` in `Rubik 11 textSecondary`; values `Rubik 11 text`, path elided in
   the **middle**.
4. **Jump-list items** (visible if any): column spacing 0 of `MenuRow`s (max `maxItems = 8`).
5. **Windows list** (visible only if `windows.length > 1`): heading `"Windows"` `Rubik 11 / 600 textSecondary`
   leftMargin 8, bottomMargin 2; then up to 8 `MenuRow`s: image = window icon (or app icon), label = title,
   bold if active, end glyph `close`. Row click → focus window; end button → close window.
6. **Actions** `Flow`, width 280, spacing 6, chips (wrap as needed):
   - `keep` "Pin" / `keep_off` "Unpin" — only if `pinnable && known` (`known` = id non-empty and not `window:`).
   - `folder_open` "Folder" — only if `stats.path` non-empty.
   - `close` "Close" (1 window) / "Close all" (>1) — only if windows > 0.
   - `dangerous` "End task" → first click label becomes **"Click again to end"** for **3000 ms**
     (`endTimeout`), second click within that time kills; only if `program !== ""` and `safeProgram`
     (`/^[\w .()+\-]+$/`).

`MenuRow`: height **32**, radius **8**, fill `text` @ **0.08** while hovered else transparent; inner row
leftMargin 8, rightMargin 4, spacing 10: 18×18 slot (image 18×18, or emoji `iconText` in Rubik 14, or glyph
Material Symbols **18** in `textSecondary`); label `Rubik 12`, weight 600 if `strong`, colour `text`, elide right;
optional end button **24×24** radius 12, fill `text` @ 0.18 hovered / 0.08, glyph 16 px `text`, **visible only
while the row is hovered**. Row tap ignored when the tap is on the visible end button.
Jump-item glyph by `kind`: `window→open_in_new`, `private→visibility_off`, `profile→terminal`, `folder→folder`,
`explorer→folder_open`, `recycleBin→delete`, else `arrow_outward`. Recycle Bin label:
`"Empty · N items, <size>"` if items > 0, else `"The Recycle Bin is empty"` (tap does nothing then).

`Action` chip: height **30**, radius **15**, width = content + 20, fill `text` @ **0.16** hovered / **0.07**;
row spacing 6: glyph Material Symbols 16 `text`, label `Rubik 12 text`. Pointing hand.

## 4. Interactions

| Input | Where | Effect |
|---|---|---|
| Hover | button | background hover tint; shared panel opens for this app (see 3) |
| Left click (tap, released without drag) | button | no windows → `launch(id)`; else `apps.activate(hwnd)` of the **active window, else the last window in the list** |
| Middle click | button | `launch(id)` (always starts another instance) |
| Right click | button | toggle info panel (3b) |
| Left drag along the bar | **pinned** button only | reorder among pinned apps (below) |
| Click | thumbnail | `apps.focus(hwnd)` |
| Click | close circle / MenuRow end button | `apps.close(hwnd)` |
| Click | MenuRow (window) | `apps.focus(hwnd)` |
| Click | jump item | `service.launch(target, arguments)`; recycle bin → `emptyRecycleBin()` |
| Click | Pin/Unpin | `service.pin(appId)` / `service.unpin(appId)` |
| Click | Folder | run `explorer.exe "/select,<path>"` (args: `["explorer.exe", "/select," + path]`) |
| Click | Close / Close all | `close(hwnd)` for every window of the app |
| Click ×2 within 3 s | End task | `taskkill.exe /F /T /IM <program>` (`program` with `.exe` appended if missing) |

Handlers are TapHandlers (fire on release; a drag past the platform drag threshold cancels the tap).

### Launch (`taskbar.launch(id)`)
- If `id` matches `^aumid:([^!|]+)$` (an app-set AUMID without `!`, e.g. `aumid:Brave`,
  `aumid:com.squirrel.Discord.Discord`) → run `explorer.exe "shell:AppsFolder\<aumid>"` (YASB's own launcher
  would try to open such an id as a file and fail).
- Otherwise → `TaskbarApps.launch(id)` → `PinManager.launch_pinned_app` (from pyc strings): `aumid:` (Store,
  contains `!`) → `shell:AppsFolder\<aumid>`; `path:<exe>[|args]` → the pin's `shortcut_path` if it exists (ShellExecute
  like `os.startfile`), else the exe with args via `Popen(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)`,
  falling back to ShellExecute verb `runas` on elevation-required; `explorer:<folder|shell:…|::{CLSID}>` →
  `explorer.exe <target>`. Jump items call `launch(target, arguments)` where arguments append after the app's own.

### Activate / focus / close (window_actions.pyc, inferred)
- `activate(hwnd)`: resolve `(base = GetAncestor(GA_ROOTOWNER), focus = GetLastActivePopup(base))`. If the
  foreground window's root owner is `base` and it can minimize (`WS_MINIMIZEBOX` and enabled) → minimize
  (`WM_SYSCOMMAND SC_MINIMIZE`, fallback `ShowWindowAsync`). Else if iconic → restore (`SC_RESTORE`), then
  `set_foreground` (SetWindowPos HWND_TOP async + SetForegroundWindow; `force_foreground_focus` uses
  AttachThreadInput). A `QTimer.singleShot` is involved (small delay; exact value unknown).
- `focus(hwnd)`: restore if minimized + bring to front, never minimizes.
- `close(hwnd)` = `close_application(hwnd, force=False)`: `SendMessageTimeout(root_owner, WM_SYSCOMMAND, SC_CLOSE,
  SMTO_ABORTIFHUNG)`; if hung → `PostMessage(WM_CLOSE)`; last resort `EndTask(hwnd, FALSE, FALSE)`.

### Drag to reorder pinned apps (customised)
- `DragHandler` on pinned buttons only (`enabled: pinned && !dragHeld`), y-axis only (vertical bar), cursor closed hand.
- On start: `travel = 0`, `animateSlide = true`, `dragFrom = dragTo = pinIndex`, `dragId = app id`.
- While moving: `travel = translation.y`; `dragTo = clamp(dragFrom + round(travel / 34), 0, pinnedCount - 1)`.
- Dragged icon follows the pointer exactly (`shift = travel`, no animation), `z = 10`.
- Other pinned icons: if `dragFrom < pinIndex <= dragTo` shift `-34`; if `dragTo <= pinIndex < dragFrom` shift `+34`;
  animated **180 ms OutCubic** (only while `animateSlide`).
- On release: if `dragTo == dragFrom` → dragged icon glides back (shift becomes `(dragTo-dragFrom)*34 = 0`, 180 ms),
  `dragRelease` timer **600 ms** then clear. Else → `dragHeld = true`, dragged icon glides to
  `(dragTo - dragFrom) * 34`, call `apps.move(id, dragTo)` (rewrites `pinned_order`), restart 600 ms timer.
  When `appsChanged` arrives while `dragHeld`, clear immediately with `animateSlide = false` (icons are already in
  their new places, offsets drop without animating). Timer clears if no update arrives.
- Unpinned (running-only) apps never move; the move index is among pinned apps only.

## 5. Data sources

### YASB
- `TaskbarApps` (one per widget) over a shared `OpenWindows` / `TaskbarWindowManager` singleton:
  - **Window tracking**: shell hook messages (`RegisterShellHookWindow`: `HSHELL_WINDOWCREATED`, `WINDOWDESTROYED`,
    `ENDTASK`, `WINDOWACTIVATED`, `RUDEAPPACTIVATED`, `REDRAW` (debounced), `FLASH`, `WINDOWREPLACING/REPLACED`,
    `MONITORCHANGED`) + WinEvents (`EVENT_OBJECT_CLOAKED/UNCLOAKED`, `OBJECT_SHOW/HIDE`,
    `SYSTEM_MINIMIZESTART/END`, each handled after a short single-shot delay) + initial `EnumWindows`. Event-driven,
    no polling.
  - **Filter** (`ApplicationWindow.is_taskbar_window` / `can_add_to_taskbar`): IsWindow, visible, has title,
    not `WS_EX_TOOLWINDOW`, (no owner or `WS_EX_APPWINDOW`), `WS_EX_NOACTIVATE` excluded unless appwindow, no
    `ITaskList_Deleted` prop, not an immersive shell surface (`ApplicationFrameWindow`/`Windows.UI.Core.CoreWindow`
    owned by explorer, `StartMenuSizingFrame`, `Shell_LightDismissOverlay`, `ImmersiveBackgroundWindow`,
    `SearchPane`, `NativeHWNDHost`, `Shell_CharmWindow`, `ImmersiveLauncher`), ignored classes (`Button`,
    `Progman`, `WorkerW`, `SysHeader32`, `DirectUIHWND`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, `SysListView32`,
    `DV2ControlHost`, `SHELLDLL_DefView`, `ForegroundStaging`, `msctls_statusbar32`, `#32768`,
    `XamlExplorerHostIslandWindow_WASDK`, `ApplicationManager_DesktopShellWindow`,
    `Windows.Internal.Shell.TabProxyWindow`, `Windows.UI.Input.InputSite.WindowClass`,
    `Microsoft.UI.Content.PopupWindowSiteBridge`, `Microsoft.UI.Content.DesktopChildSiteBridge`,
    `Microsoft-Windows-Sts-ComponentHost-Elevated`, `Windows.UI.Composition.DesktopWindowContentBridge`),
    ignored processes (default includes `SearchHost.exe`), and "ghost" pre-launched UWP windows
    (`ApplicationFrameHost.exe`, cloaked and `IVirtualDesktopManager::GetWindowDesktopId` → no desktop).
    Cloaked windows are **kept** (`keep_cloaked_tasks`) so komorebi's hidden workspaces stay listed.
  - Per window: `hwnd, title, process, className, active, flashing, cloaked, canMinimize, monitor, minimized, icon`.
    Per app: `id, name, icon, pinned, windows[]`. Windows filtered to this bar's screen (`screenName` →
    `MonitorFromWindow` match); pinned apps listed regardless.
  - **App id**: `aumid:<AppUserModelID>` (window property store / package), else `path:<exe>` (`|<args>` for
    `mmc.exe` / `rundll32.exe` hosts), `explorer:<folder>` for File Explorer windows, `window:<hwnd>` fallback
    (unknown → can't pin/launch).
  - **Icons**: image-provider URLs ending in `/<iconRevision>`; the widget rewrites that suffix with the current
    `apps.iconRevision` to force reload. Pinned icon source: Store app id, else the pin's shortcut, else exe/tool
    file/folder. Window icon from the window.
  - `flashing` from `HSHELL_FLASH`, cleared on activation.
  - `jumpList(appId)` → `{name, items:[{kind, text, target, arguments, icon?, iconText?, items?, bytes?}]}`:
    Edge/Chrome "New window" + "New InPrivate window"/"New Incognito window" (`--inprivate`/`--incognito`),
    Firefox/Zen "New window"/"New private window" (`-new-window`/`-private-window`), VS Code (`code.exe`,
    `code - insiders.exe`) new window, Windows Terminal profiles (parsed from `%LOCALAPPDATA%\Packages\
    Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json` (or Preview), non-hidden profiles,
    launched with `-p <profile>`), File Explorer + Quick Access pinned folders (`Shell.Application`
    `NameSpace(shell:::{679f85cb-0220-4080-b29b-5540cc05aab6})`), Recycle Bin (`kind recycleBin`, `items`,
    `bytes`, from the RecycleBinMonitor).
- `WindowThumbnail`: `DwmRegisterThumbnail(popoutHwnd, srcHwnd)`; `DwmQueryThumbnailSourceSize` → sourceWidth/Height;
  `DwmUpdateThumbnailProperties` with `DWM_TNP_RECTDESTINATION | RECTSOURCE | OPACITY | VISIBLE |
  SOURCECLIENTAREAONLY`, dest rect = item rect mapped to scene × devicePixelRatio, intersected with ancestor clips,
  opacity = product of ancestor opacities. Re-placed every frame (`afterAnimating`) so it follows the sliding panel.
- AppInfo stats: on creation runs
  `powershell.exe -NoProfile -NonInteractive -Command "$p = @(Get-Process -Name '<base>' -ErrorAction SilentlyContinue); $s = ($p | Where-Object StartTime | Sort-Object StartTime | Select-Object -First 1).StartTime; [pscustomobject]@{ path = ($p | Where-Object Path | Select-Object -First 1).Path; memory = ($p | Measure-Object WorkingSet64 -Sum).Sum; count = $p.Count; started = if ($s) { $s.ToString('g') } else { '' } } | ConvertTo-Json -Compress"`
  (`base` = program without `.exe`; skipped unless `safeProgram`). One-shot, each time the info panel opens.

### Native Rust suggestions
- Tracking: `SetWinEventHook(EVENT_OBJECT_CREATE..EVENT_OBJECT_UNCLOAKED, WINEVENT_OUTOFCONTEXT)` +
  `RegisterShellHookWindow` + `RegisterWindowMessageW("SHELLHOOK")`; seed with `EnumWindows`. Apply the filter above
  (`GetWindowLongPtrW(GWL_EXSTYLE)`, `GetWindow(GW_OWNER)`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `GetPropW`).
- Foreground: `GetForegroundWindow` + `EVENT_SYSTEM_FOREGROUND`. Monitor: `MonitorFromWindow`.
- App id: `SHGetPropertyStoreForWindow` → `PKEY_AppUserModel_ID`; for packaged processes
  `GetApplicationUserModelId(hProcess)`; else `QueryFullProcessImageNameW`. For ApplicationFrameHost windows use the
  child `Windows.UI.Core.CoreWindow`'s process.
- Icons: `WM_GETICON (ICON_SMALL2/ICON_BIG)` via `SendMessageTimeoutW`, `GetClassLongPtrW(GCLP_HICON[SM])`; for
  pins and Store apps `SHCreateItemFromParsingName("shell:AppsFolder\<aumid>" or shortcut path)` +
  `IShellItemImageFactory::GetImage(SIIGBF_ICONONLY)`. Convert HICON → BGRA with `GetIconInfo`/`GetDIBits` → D2D bitmap.
- Thumbnails: `DwmRegisterThumbnail` against the **popout's top-level HWND**; update dest rect every animation
  frame; physical pixels; unregister on hide/minimize. DWM thumbnails ignore your Direct2D transforms (spring
  squash) — only rect/opacity/clip can be matched.
- Stats (instead of PowerShell): `CreateToolhelp32Snapshot` → processes by exe name; `OpenProcess(
  PROCESS_QUERY_LIMITED_INFORMATION)` → `K32GetProcessMemoryInfo` (WorkingSetSize), `GetProcessTimes`
  (earliest creation time), `QueryFullProcessImageNameW`. Format start time like .NET `'g'` (culture short date +
  short time: `GetDateFormatEx(DATE_SHORTDATE)` + `GetTimeFormatEx(TIME_NOSECONDS)`).
- Kill: run `taskkill.exe /F /T /IM <exe>` (simplest, matches tree kill) or `TerminateProcess` over the tree.
- Recycle bin: `SHQueryRecycleBinW(NULL, &info)` (i64NumItems, i64Size); empty with `SHEmptyRecycleBinW`.
- Quick Access: `IShellFolder` of `shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}`.

## 6. Config / persisted settings

- `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` → key `"taskbar"` (bool) — on/off.
- `%LOCALAPPDATA%\YASB\services\taskbar\pins.json` (read/write, UTF-8, indent 2, shared with YASB's own Taskbar):
  ```json
  { "pinned_apps": { "<id>": { "title": "Brave", "shortcut_path": "C:\\...\\Brave.lnk" }, ... },
    "pinned_order": ["aumid:SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "aumid:com.squirrel.Discord.Discord",
                     "aumid:Brave", "path:C:\\...\\EpicGamesLauncher.exe", "path:C:\\Program Files (x86)\\Steam\\steam.exe"] }
  ```
  A `pins.json.bak` exists too. `shortcut_path` optional. Reorder = rewrite `pinned_order`; pin = add to both
  (at end, or at a position); unpin = remove from both.
- Widget-level properties (hardcoded defaults): `iconSize 16, itemSize 26, spacing 8, previewWidth 280,
  previewMaxHeight 180, maxPreviews 4, ignoreProcesses [], animationDuration 320`; AppInfo `maxItems 8`.

## 7. Edge cases / gotchas

- AUMIDs without `!` must go through `explorer.exe shell:AppsFolder\…`; with `!` they're Store apps.
- Panel stays tied to the *button*; if the app's last window closes while the panel shows, the button is destroyed and
  the panel closes where it was (`keptStart`).
- Right-click info panel spawns a process query every time it opens; values show `–` until it returns.
- End task requires double-click within 3 s; label changes in place (chip width changes).
- Minimized windows show only their header row (no thumbnail).
- Clicking an icon whose window is already foreground minimizes it (Windows taskbar behaviour).
- `active` (accent long dot) means a window of that app is the foreground window, even on another workspace.
- Drag uses the platform drag threshold before starting; a short move still counts as a tap.
- Thumbnail sizing: wide windows → 280 wide, tall windows capped at 180 high.
- Hover over gaps between buttons: frame's hit test only matches a part whose rect contains the pointer, then falls
  back to `item.popout` — the taskbar Item itself has no `popout`, so the 8 px gaps match nothing → hoveredWidget
  null → close timer 80 ms (but `barHolds` keeps an open panel while the pointer is along the panel's span).
