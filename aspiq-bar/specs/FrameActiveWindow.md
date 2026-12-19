# FrameActiveWindow — reimplementation spec

Sources: `C:\Users\Aspiq\.config\yasb\widgets\FrameActiveWindow\FrameActiveWindow.qml` (169 lines) and, for the
right-click view, `C:\Users\Aspiq\.config\yasb\widgets\FrameTaskbar\AppInfo.qml` (449 lines, shared with FrameTaskbar).
Theme: `themes\matugen.qml`.

## 1. Purpose and placement

* Shows the **foreground window** on a vertical bar: its icon, with its title below it rotated 90° (reads top→bottom).
* Hover → shared popout panel with app icon, app name, window title and a **live DWM thumbnail** of the window.
* Right-click → the panel switches to the app's details (AppInfo: memory/processes/windows, start time, file,
  jump-list items, window list, Folder/Close/End task actions). Middle-click → close the window.
* Bar: `frame-left` (edge `left`, 48 px). Slot: **center** (only widget there). The center slot gets an equal share
  of the bar's free length (`Bar.qml sectionLengths`: stretching sections share the space equally but none smaller
  than its content, whole pixels), and its content is centered within that section — i.e. roughly the middle third of
  the bar, not necessarily the exact screen centre.

## 2. Bar visual

Properties: `iconSize 18`, `maxTitleLength 180`, `previewWidth 320`, `previewMaxHeight 240`, `ignoreProcesses []`.
Fonts: title = bar font **Rubik**, **12 px, weight 500**, color `text` (≈ `#DEE5ED` currently).

Layout (vertical):
* `visible = tracker.hasWindow`; `implicitHeight = hasWindow ? 18 + 8 + title.width : 0`;
  `implicitWidth = max(18, title.height)` (widget box is still 48 wide).
* Icon: 18×18, horizontally centered in the 48 px box (x = 15), y = 0. Window icon decoded at 18×18, smooth.
* Title: a single-line text laid out horizontally with `width = min(naturalWidth, 180)`, **elide right** ("…"),
  plain text, then rotated **+90°** (clockwise) about its centre. Unrotated position:
  `x = (48 − width)/2`, `y = 18 + 8 + (width − height)/2` → after rotation its visual box is `height` wide,
  `width` tall, horizontally centered, starting at y = 26. Text runs downward: the start of the string is at the
  top and the glyphs' tops face **right** (toward the screen content), as with a 90° clockwise rotation.
* Text height ≈ 12 × 1.185 = 14.2 px (Rubik line height 1.185 em; Qt may round → 14–15).
* No background, no hover visual on the widget itself.
* Text shown = `tracker.text` (YASB label template `{win[title]}` → the window title; YASB's own `maxLength`/`ellipsis`
  options are not set here — QML elision at 180 px does the truncation).

## 3. Popout panel

Container behaviour belongs to Popout.qml (opens on hover immediately, closes 80 ms after leaving widget+panel+16 px
margin, padding 16, cornerRadius 24, grow 500 ms cubic-bezier(0.38,1.21,0.22,1), fade-in 300 ms, fade-out 200 ms).
Content is recreated each time the panel opens; on destruction it resets `info = false`, so every fresh open shows the
normal view.

Fonts: popup font **Rubik**; icon font **Material Symbols Rounded**.

### Normal view (`info == false`) — ColumnLayout spacing 10
1. Row (spacing 10):
   * App icon 32×32 (`tracker.icon`, decoded at 32).
   * Column (spacing 2):
     * App name: `win.app_name || win.process.name || ""`; max width `320 − 42 = 278`, elide right, **14 px weight
       600**, `text`.
     * Window title: `win.title`; max width 278, elide right, **12 px**, `textSecondary` (text @ 0.78).
2. Live thumbnail (`WindowThumbnail`, centered):
   * `aspect = sourceWidth/sourceHeight` from `DwmQueryThumbnailSourceSize`, or 16/9 if unknown.
   * `width = min(320, 240 × aspect)`, `height = width / aspect`.
     16:9 window → 320×180; 4:3 → 320×240; portrait 9:16 → 135×240; ultra-wide 21:9 → 320×137.
   * No border/radius/background of its own (DWM draws the window's own content, square corners).
Panel content width = max(row, thumbnail) — typically 320 → panel depth 352.

### Info view (`info == true`, after right-click) — AppInfo, `panelWidth: 320`
Inputs: `service` = a `TaskbarApps` instance; `app` = the TaskbarApps app whose windows contain `win.hwnd` (or null);
`name = win.app_name`; `icon = tracker.icon`; `process = win.process.name`; colors `text`/`textSecondary`.
`maxItems = 8`. `program = process || windows[0].process`. `known = app.id != "" && !app.id.startsWith("window:")`.
`safeProgram = /^[\w .()+\-]+$/.test(program)`.

ColumnLayout spacing 10, every section `preferredWidth 320`:
1. **Header** row spacing 10: icon 32×32 (`app.icon || icon`); column spacing 2: name
   (`jump.name || app.name || name || program`, 14 px 600 `text`, elide) and
   `program + (app.pinned ? " · pinned" : "")` (12 px `textSecondary`, elide).
2. **Stats** row spacing 6: three equal tiles (fillWidth, height 48, radius 10, fill `text` @ 0.06), each a centered
   column spacing 1: value 14 px 600 `text`, label 10 px `textSecondary`.
   * Memory: `stats.memory` → `≥ 1 GiB ? (b/2^30).toFixed(1)+" GB" : round(b/2^20)+" MB"`, else `–` (U+2013).
   * Processes: `stats.count` or `–`.
   * Windows: `app.windows.length` (0 if no app).
3. **Started / File** grid (2 columns, columnSpacing 12, rowSpacing 4, leftMargin 4; visible if either is non-empty):
   labels 11 px `textSecondary`; values 11 px `text`; File path elided in the **middle**.
4. **Jump-list items** (visible if any; up to 8), MenuRows (below). Glyph by kind: `window→open_in_new (U+E89E)`,
   `private→visibility_off (U+E8F5)`, `profile→terminal (U+EB8E)`, `folder→folder (U+E2C7)`,
   `explorer→folder_open (U+E2C8)`, `recycleBin→delete (U+E872)`, other → `arrow_outward (U+F8CE)`. Item may instead
   carry `icon` (image) or `iconText` (emoji/text, drawn in Rubik 14 px). Recycle bin label:
   `Empty · N items, <size>` or `The Recycle Bin is empty`. Click → `service.launch(target, arguments)`, or empty the
   recycle bin if it has items.
5. **Windows** list (visible only if the app has > 1 window): caption `Windows` (11 px 600 `textSecondary`, leftMargin
   8, bottomMargin 2), then up to 8 MenuRows: image = window icon or app icon, label = title, bold if active window,
   end glyph `close` (U+E5CD). Click → focus that window; click the end button → close it.
6. **Actions** Flow (wraps), spacing 6. Action pill: width = content + 20, height 30, radius 15, fill `text` @ 0.16
   hovered / 0.07 otherwise, row spacing 6: glyph 16 px + label 12 px, both `text`; pointing hand.
   * `Pin`/`Unpin` (`keep` U+E6AA / `keep_off` U+E6F9) — only when `pinnable` (false here → never shown).
   * `Folder` (`folder_open`) — when `stats.path` known → `explorer.exe /select,<path>`.
   * `Close` / `Close all` (`close`) — when app has windows → close every window of the app.
   * `End task` (`dangerous` U+E99A) — when program known and safe. First click → label `Click again to end`,
     3000 ms timer reverts; second click within 3 s → `taskkill.exe /F /T /IM <program>.exe` (adds `.exe` if
     missing).

MenuRow: fillWidth × 32, radius 8, fill `text` @ 0.08 when hovered else transparent; inner row margins left 8 /
right 4, spacing 10: 18×18 icon slot (image, or glyph 18 px `textSecondary`, or iconText 14 px Rubik), label
fillWidth 12 px (600 if strong) `text` elide right, optional end button 24×24 radius 12 fill `text` @ 0.18 hovered /
0.08, glyph 16 px `text`, visible only while the row is hovered. Clicking the row (not on the end button) → tapped.

Process stats are fetched **once per AppInfo creation** (each right-click toggle into info view creates it):
```
powershell.exe -NoProfile -NonInteractive -Command
  "$p = @(Get-Process -Name '<program without .exe>' -ErrorAction SilentlyContinue); $s = ($p | Where-Object StartTime | Sort-Object StartTime | Select-Object -First 1).StartTime; [pscustomobject]@{ path = ($p | Where-Object Path | Select-Object -First 1).Path; memory = ($p | Measure-Object WorkingSet64 -Sum).Sum; count = $p.Count; started = if ($s) { $s.ToString('g') } else { '' } } | ConvertTo-Json -Compress"
```
(`started` = culture "g" format, e.g. `19/12/2026 9:41 AM` for en-MY.) Skipped if program isn't "safe".

**Rust:** `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` → all processes whose exe name matches (case-insensitive);
per pid `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `GetProcessMemoryInfo` (WorkingSetSize, sum),
`QueryFullProcessImageNameW` (first non-empty), `GetProcessTimes` (earliest creation) formatted with
`GetDateFormatEx`/`GetTimeFormatEx` short formats. Do it on a worker thread; much faster than PowerShell.

## 4. Interactions

| input | action |
|---|---|
| hover | open panel (normal view) |
| right-click (anywhere on the widget) | toggle `info` (normal ↔ details view). Since hovering already opened the panel, this swaps its contents; the panel resizes with its spring animation |
| middle-click | if `win.hwnd`: close window → YASB `close_application`: `SendMessageTimeoutW(root owner, WM_SYSCOMMAND, SC_CLOSE, …)`, if the window is hung fall back to `PostMessageW(WM_CLOSE)` |
| left click | nothing |
| wheel | nothing |
| AppInfo controls | as listed in §3 |

## 5. Data sources

### Foreground window — YASB `ActiveWindowTracker` (`core/services/active_window/tracker.py`)
Set with `screenName = bar.screenName`, `ignoreProcesses = []`. Exposes `hasWindow`, `text`, `icon` (image URL),
`window` map: `hwnd`, `title`, `class_name`, `process {name, pid?, …}`, `app_name`, `monitor_info`, `path`.
Mechanism (from the compiled module):
* `SetWinEventHook` for `EVENT_SYSTEM_FOREGROUND`, `EVENT_OBJECT_NAMECHANGE` (title changes; throttled for some
  classes — `THROTTLED_CLASSES`/`THROTTLE_MS`, values not recoverable from the bytecode), `EVENT_SYSTEM_MOVESIZEEND`,
  `EVENT_SYSTEM_MINIMIZESTART/END`, `EVENT_OBJECT_CLOAKED`, plus a shell hook (`HSHELL_WINDOWACTIVATED`,
  `HSHELL_RUDEAPPACTIVATED`, `HSHELL_WINDOWDESTROYED`, `HSHELL_REDRAW`, `HSHELL_MONITORCHANGED`), and a timer that
  re-evaluates `GetForegroundWindow()`.
* Ignored: own process; titles `""`, `FolderView`, `Program Manager`, `Search`, `Start`, `OperationStatusWindow`,
  the app-bar title; classes `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`,
  `TopLevelWindowForOverflowXamlIsland`, `Windows.UI.Core.CoreWindow`; processes `SearchHost.exe`, `komorebi.exe`,
  `yasb.exe`, `Flow.Launcher.exe`. (Exact list partially inferred from strings — verify behaviour: when an ignored
  window takes focus it's ambiguous whether the last valid window stays shown or the widget hides; YASB typically keeps
  the previous one.)
* `app_name`: UWP frames (`ApplicationFrameWindow` / `ApplicationFrameHost.exe`) → name from the window's AUMID;
  otherwise from the process (file description of the exe, fallback exe name).
* `hasWindow` false → widget hidden (0 height).
* `monitorExclusive` isn't set (default presumably false) → shows the foreground window regardless of monitor.

**Rust:** `SetWinEventHook(EVENT_SYSTEM_FOREGROUND..)` + `EVENT_OBJECT_NAMECHANGE` filtered to the current
foreground hwnd (`idObject == OBJID_WINDOW`), out-of-context on the UI thread; `GetWindowTextW`, `GetClassNameW`,
`GetWindowThreadProcessId` → `QueryFullProcessImageNameW` → `GetFileVersionInfoW` `FileDescription`; UWP:
`SHGetPropertyStoreForWindow` `PKEY_AppUserModel_ID`, display name via `SHCreateItemInKnownFolder`/
`shell:AppsFolder\<AUMID>` `IShellItem::GetDisplayName`. Icon as in FrameKomorebi spec (WM_GETICON → class icon →
exe icon; 18 px for the bar, 32 px for the panel — request `ICON_BIG`/exe 32 px for the panel for sharpness).
Debounce title changes (~100 ms) for chatty apps (browsers, terminals).

### Live preview — YASB `WindowThumbnail`
`DwmRegisterThumbnail(popupHwnd, targetHwnd)`, `DwmQueryThumbnailSourceSize` → sourceWidth/Height,
`DwmUpdateThumbnailProperties` with `DWM_TNP_RECTDESTINATION | RECTSOURCE | VISIBLE | OPACITY |
SOURCECLIENTAREAONLY`; destination rect = the item's scene rect × devicePixelRatio, **intersected with its clip
parents** (so it's clipped to the panel during the grow animation), opacity = product of item + ancestors' opacity
(so it fades with the contents). DWM draws on top of the window's own content. Unregistered when the item is
destroyed or hwnd changes. Exact `fSourceClientAreaOnly` value unknown (likely false = whole window).

**Rust:** identical APIs. Update the destination rect and opacity every animation frame of the panel; set
`fVisible = false` while the panel is hidden/fading to 0; unregister on close. Thumbnails must be registered against
the top-level panel HWND.

### TaskbarApps (for close, app lookup, jump lists, window list)
YASB `core/services/taskbar/apps.py`: enumerates taskbar-eligible top-level windows grouped by app id (AUMID or exe
path), each `{id, name, icon, pinned, windows[{hwnd, title, icon, process, active}]}`; `focus(hwnd)` →
`set_foreground`; `close(hwnd)` → `close_application`; `jumpList(id)` → items for browsers (Edge/Chrome/Brave/Firefox/
Zen: New window / New InPrivate|Incognito|private window), VS Code (new window), Windows Terminal profiles (read from
`%LOCALAPPDATA%\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json`, non-hidden profiles),
File Explorer (Quick Access pinned folders via `Shell.Application` NameSpace, plus Recycle Bin with item count/bytes
via `SHQueryRecycleBinW`). `launch(target, args)`, `emptyRecycleBin()` (`SHEmptyRecycleBinW`).
This is the largest dependency; FrameTaskbar's spec likely covers it — share the implementation.

## 6. Config / persisted settings
None read or written by this widget. (AppInfo's pin/unpin would write YASB's pin store, but `pinnable` is false here.)

## 7. Edge cases / gotchas
* Rotated text: measure unrotated, clamp to 180 px, elide, then draw with a 90° transform
  (`D2D1::Matrix3x2F::Rotation(90, centre)`). The widget's height depends on the **elided** width, so the center slot
  re-centres whenever the title changes length.
* Title changes very often (browsers, terminals) → re-layout of the center slot each time.
* `info` is reset only when the panel content is destroyed. In practice the pointer is over the widget when it
  right-clicks, so the panel is already open. If `info` were toggled while the panel is closed, the next open would
  go straight to the details view. This is an ambiguous edge case. Either replicate it or reset `info` on open.
* AppInfo needs `app` = TaskbarApps entry containing the hwnd; for windows TaskbarApps doesn't list (tool windows),
  app is null → name falls back to `win.app_name`, Windows count 0, no Close action.
* Thumbnail of a minimized window is empty/last frame; of a cloaked window (other komorebi workspace) is blank —
  fine since it's the foreground window.
* Middle-click closes via SC_CLOSE on the root owner, so dialogs close their owner window — matches YASB.
* Weight differs between bar and panel: bar title 12 px weight 500; panel window title 12 px weight 400 (secondary).
