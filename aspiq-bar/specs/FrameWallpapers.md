# FrameWallpapers - wallpaper picker

Sources: `widgets/FrameWallpapers/FrameWallpapers.qml`, `widgets/FrameWallpapers/wallpaper-engine.ps1`,
`widgets/FrameWelcome/ThemeSettings.qml`, YASB `WallpaperLibrary` (`core/services/wallpapers/*.pyc`),
Wallpaper Engine's `config.json`. Related: FrameWallpaperSync.md, Theme.md (apply.ps1), Frame-core.md (geometry).

## 1. Purpose / placement
A grid of wallpapers in a panel that grows **down out of the top border bar**, centred on the screen, opened by a
hotkey (default **Alt+Shift+U**) on the screen under the pointer. Source: Wallpaper Engine (WE) wallpapers, or
picture folders. Picking one sets it on that monitor and recolours the theme. The widget sits in frame-top's center
slot with `implicitWidth/Height 0` (takes no room, draws nothing on the bar). With `screens: [primary]` only one
instance exists.

Current state on this PC: `wallpaperSource = "auto"`, WE installed at
`C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine`, no playlist named "YASB" -> **engine mode with
all 129 wallpapers** (89 `.jpg` previews, 40 `.gif` previews).

## 2. Visual layout

### 2.1 Constants
| property | value |
|---|---|
| columns | 3 |
| cardWidth x cardHeight | 200 x 112 |
| cardRadius | 10 |
| cardSpacing | 12 |
| cell | `cellWidth = 200 + 12 = 212`, `cellHeight = 112 + 30 + 12 = 154` |
| visibleRows | 3.6 (a partial 4th row hints at scrolling) |
| fillet / cornerRadius / padding | 18 / 24 / 16 |
| spatialDuration / curve | 450 ms, cubic-bezier(0.38, 1.21, 0.22, 1) |
| fadeDuration | 220 ms |
| panelColor | `bar.color` = theme `background` |
| name font | `theme.popup.font.family` (Rubik) 12 px |
| icon font | `theme.popup.iconFont.family` (Material Symbols Rounded) |

### 2.2 Panel geometry (top bar 1920 x 10 at y 0)
```
gridHeight  = round(3.6 * 154) = 554
targetDepth = 554 + 2*16 = 586
length      = 3*212 + 2*16 = 668        (panel along the bar)
window: w = length + 2*fillet = 704;  h = ceil(586*1.15) = 674
        x = round(bar.globalX + (bar.width - 704)/2) = 608   (centred on the bar = the whole screen, NOT the work area;
                                                            with the 48 px left bar it is 19 px left of the visible centre)
        y = round(bar.globalY + bar.height) = 10
panel inside window: along x from start = 18 to 686 (screen 626..1294), depth shownDepth = 586*reveal
```
Outline = Frame-core 5.3 with `s = 18, l = 668, f = 18, c = 24`, hanging from the top edge (concave 18-px fillets
into the top bar at x 608..626 and 1294..1312, convex 24-px bottom corners; shallow "mound" form while
`shownDepth < 42`). **No shadow** (unlike Popout/FrameDrawer), no border. Fill = panelColor, Qt CurveRenderer.

Body: `x = 18, y = 0, w = 668, h = shownDepth`, clipped. The GridView is anchored to the body's **bottom**, left and
right with 16 px margins: grid `w = 636`, `h = 554`, so it slides down out of the bar with the panel.
Grid `opacity = contentsShown`.

### 2.3 Grid
- Model: `items.length + 1`; cell 0 is "Random", cells 1..n are `items[i-1]`.
- `cellWidth 212`, `cellHeight 154`, vertical flick/scroll, `boundsBehavior StopAtBounds` (no overscroll bounce),
  clip, vertical `ScrollBar` (Qt FluentWinUI3 ScrollBar: thin bar on the right edge that widens on hover; exact
  metrics are the Fluent style's - ambiguous, a 4-6 px rounded thumb in `text` at reduced alpha is close),
  `keyNavigationEnabled` (arrow keys move `currentIndex`, view follows). No highlight delegate.
- Mouse wheel scrolls (Qt default wheel step).

### 2.4 Card (cell 212 x 154)
- Frame at `(6, 6)` size 200 x 112 (`cardSpacing/2` inset).
  1. Placeholder: rounded rect r10, `theme.colors.backgroundSecondary`.
  2. Picture: the preview file, `fillMode PreserveAspectCrop` (cover, centred), decoded at
     `round(200*dpr) x round(112*dpr)`, loaded asynchronously, clipped to a r10 rounded rect (MultiEffect mask).
     Shown only once loaded (placeholder until then). Animated GIF previews show **their first frame** (static
     `Image`, not AnimatedImage).
  3. Random card: the picture of `items[0]` with `saturation -0.6`, `brightness -0.25` (MultiEffect), plus the glyph
     `shuffle` (U+E043) 26 px, `#ffffff`, centred.
  4. Border overlay r10, transparent fill: `2 px theme.colors.accent` if current; else `2 px theme.colors.border`
     if highlighted (keyboard current item OR mouse hover); else none. (No animation.)
  5. Current badge: circle 20 x 20 r10 `accent`, top-right with 8 px margins, glyph `check` (U+E5CA) 11 px in
     `textOnAccent`.
- Title below the frame: top = frame bottom + 6, width 200, elide right, Rubik 12 px; `text` colour and weight 600
  for the current and the Random card, else `textSecondary` weight 400. Random card title "Random"; others
  `item.title` (WE project title, or the file's base name in folders mode).
- Cursor: pointing hand over cards.

## 3. Open / close and animations
- `toggle()`: open if hidden or exiting, else close. Triggered by the hotkey (`Hotkey { keys:
  ThemeSettings.wallpapersHotkey; screen: "cursor" }` -> the instance on the monitor under the pointer).
- `open()`: stop exit, `framesUntilHidden = 0`, if source != "folders" re-run the WE listing (async), if not engine
  mode `library.refresh()`, `place()`, `show()`, `raise()`, `requestActivate()` (takes keyboard focus),
  focus the grid, start `enter`.
- `enter` (parallel): `reveal 0 -> 1`, 450 ms, cubic-bezier(0.38,1.21,0.22,1); `contentsShown 0 -> 1`, 220 ms
  **OutCubic**.
- `exit` (parallel): `reveal -> 0`, 450*0.7 = **315 ms InCubic**; `contentsShown -> 0`, 220*0.7 = **154 ms InCubic**.
  On finish: 2 more frames, then hide, reset reveal/contentsShown.
- Closes on: Escape (grid key handler), the hotkey again, picking a card, the window losing activation
  (`onActiveChanged`, i.e. click anywhere outside / Alt+Tab), a press inside the window but outside the body.
- Window: PopupWindow, `Tool | Frameless | WindowStaysOnTopHint | NoDropShadow`, **focusable**, transparent,
  `transientParent null`, title "Frame Wallpapers".
- On open the grid's current item is set by `readCurrent()` (see 5) and positioned with
  `positionViewAtIndex(current, GridView.Contain)` (scroll minimally so it is fully visible).

## 4. Interactions
| input | effect |
|---|---|
| Alt+Shift+U (configurable, `ThemeSettings.wallpapersHotkey`) | toggle on the screen under the pointer |
| click card i | `currentIndex = i`; `pick(i)` |
| Arrow keys | move current cell (3 columns), view follows |
| Enter / Return | `pick(currentIndex)` |
| Escape | close |
| wheel / scrollbar drag | scroll |
| hover card | 2 px `border`-colour outline |

### pick(index), engine mode
```
choice = index == 0 ? floor(random() * items.length) : index - 1
run:  "<engine>/wallpaper64.exe" -control openWallpaper -file "<items[choice].project>" -monitor <monitor>
if monitor == 0:
  run powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <yasb>/matugen/apply.ps1
      -Image "<items[choice].preview>" -Scheme <ThemeSettings.scheme> -Mode <ThemeSettings.schemeMode>
selected["Monitor<monitor>"] = items[choice].folder   (optimistic)
readCurrent(); close()
```
- `engine` = `C:/Program Files (x86)/Steam/steamapps/common/wallpaper_engine`; `project` = `.../project.json`.
- `monitor` = index of this bar's screen in `Qt.application.screens` (Qt's order == Windows' order, which WE uses
  for `-monitor N` / `MonitorN`). 0 on this single-monitor PC.
- The preview recolour is immediate; WE then updates Windows' wallpaper snapshot (~6 s later) and
  FrameWallpaperSync recolours again from the real picture (two theme changes per pick; the second may differ a little).
  matugen reads the `.gif` preview's first frame.
- Random does not avoid repeating the current wallpaper.

### pick(index), folders mode
`index 0 -> library.setRandomWallpaper()` (random file, avoids the last random pick), else
`library.setWallpaper(items[index-1].preview)`; close. YASB's WallpaperManager sets it through COM
`IDesktopWallpaper::SetWallpaper` (monitor id, or every screen), after a full-screen transition
(`animation: "circle"`; YASB transitions are Windows.UI.Composition visuals: circle, circle_top, diamond, split,
zoom, hyperspeed, sweep - the QML comment's "slide_top" is not in YASB's list). No `-Image` recolour - the
registry change triggers FrameWallpaperSync.

## 5. Data sources
### 5.1 wallpaper-engine.ps1 `-Engine <dir> -Playlist <name>` (run on widget creation and on every open)
Command: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File wallpaper-engine.ps1 -Engine
"C:/Program Files (x86)/Steam/steamapps/common/wallpaper_engine" -Playlist YASB`. Output UTF-8 JSON (leading BOM
stripped by the QML). Steps:
1. Roots: `<steamapps>\workshop\content\431960` (= `Split-Path (Split-Path $Engine)` + `workshop\content\431960`),
   `<Engine>\projects\myprojects`, `<Engine>\projects\defaultprojects`.
2. Reads `<Engine>\config.json`. Playlist filter: for every top-level property (user names; also
   `?installdirectory` etc.) look at `.general.playlists[]` for `name == Playlist`; its `items` are paths of project
   files -> keep their folders (backslashes -> `/`). Last matching user wins. No such playlist -> no filter.
3. For each subfolder of each root (skipped if not in the playlist): parse `project.json`; skip if unreadable, no
   `preview`, or the preview file missing. Emit `{ title: project.title or folder name, preview: <folder>/<preview>,
   project: <folder>/project.json, folder: <folder> }`, all with `/`.
4. `selected`: for each user, `.general.wallpaperconfig.selectedwallpapers` -> `{ MonitorN: Split-Path(file) }`
   (e.g. `Monitor0: .../431960/3466543768` from `.../3466543768/blind-angel-moewalls-com.mp4`).
5. Output `{ items: [...] sorted by title (PowerShell culture-aware string sort), selected: {...} }` compressed.
- Results: `engineItems = items`, `engineFound = items.length > 0`, `selected = result.selected`, `readCurrent()`.
  Errors only log. Runtime ~0.5-2 s (PowerShell start + 129 json reads), so on open the grid shows the previous
  list until it returns.

### 5.2 Mode decision
`engineMode = source == "wallpaperengine" || (source == "auto" && engineFound)`; `source` from
`ThemeSettings.wallpaperSource` ("auto" | "folders" | "wallpaperengine"). For "folders" the listing never runs.

### 5.3 Folders mode (YASB WallpaperLibrary)
`folders = [ThemeSettings.wallpaperFolder]` or empty -> the user's Pictures folder. YASB scans off-thread for files
whose extensions Windows can use (jpg/jpeg/png/bmp/gif/tif/tiff, +webp on builds that support it), sorted by
`StrCmpLogicalW` name order; item `{ title: file name, preview: path, folder: path }`. `currentIndex(screenName)` =
index of the file `IDesktopWallpaper::GetWallpaper(monitorId)` shows. Not used on this PC.

### 5.4 Current wallpaper (`readCurrent`)
Engine mode: `current = items.findIndex(item.folder == selected["Monitor"+monitor])`; folders: library index.
`grid.currentIndex = current >= 0 ? current + 1 : 0`.

### 5.5 Native Rust equivalents
- Listing: read `config.json` and each `project.json` with serde_json directly (no PowerShell); cache the list,
  rescan with a background thread on open (or watch the workshop folder with ReadDirectoryChangesW).
  Steam library path: read `HKCU\Software\Valve\Steam\SteamPath` + `steamapps\libraryfolders.vdf` if WE might not be
  in the default library (the QML hard-codes the default path).
- Thumbnails: decode with WIC (`IWICBitmapDecoder`, frame 0 for GIF), scale-to-cover with
  `IWICBitmapScaler` to 200x112 * DPI, cache (memory + optional disk cache keyed by path+mtime), load lazily for
  visible rows only (129 items; some GIF previews are several MB).
- Apply: `std::process::Command::new(engine.join("wallpaper64.exe")).args(["-control","openWallpaper","-file",
  project,"-monitor",&n.to_string()])` with `CREATE_NO_WINDOW`.
- Recolour: Theme.md native path, passing the preview image.
- Folders mode: `IDesktopWallpaper` (COM, `CLSID_DesktopWallpaper`) `GetMonitorDevicePathAt`, `SetWallpaper`,
  `GetWallpaper`; skip YASB's composition transitions or approximate with a fade.
- Window: focusable topmost tool window; close on `WM_ACTIVATE(WA_INACTIVE)`.

## 6. Persisted settings
In `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (ThemeSettings):
`wallpapersHotkey` ("alt+shift+u"), `wallpaperSource` ("auto"), `wallpaperFolder` ("" = Pictures), `scheme`,
`schemeMode`. In-widget constants (not persisted): `engine` path, `playlist` "YASB", `animation` "circle",
grid metrics. WE's own state lives in WE's `config.json` (selected wallpapers, playlists) - read only.

## 7. Edge cases
- No items: `pick()` does nothing; grid shows only the Random card (with an empty placeholder picture).
- Playlist "YASB" created later: only its wallpapers are listed (next open).
- Multi-monitor: each bar has its own picker; WE `-monitor` index taken from Qt screen order (ambiguous if WE's order
  differs). Only monitor 0's pick recolours immediately; Windows' wallpaper (registry) = primary's.
- WE not running: `wallpaper64.exe -control ...` behaviour (starts WE or no-op) is WE's - unverified.
- `selected` is updated optimistically; the next listing (next open) replaces it with WE's real state.
- The widget's `Component.onCompleted` runs the listing even before first open (so `engineFound` is known).
- Hotkey registration failure (key taken) silently disables the picker (logged only).
- Window spans x 608..1312 at y 10..684 transparent; presses in its transparent part outside the panel close it.
