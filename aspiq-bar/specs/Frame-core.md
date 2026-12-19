# Frame core: bars, Popout, FrameDrawer, FrameMenu

Sources: `~/.config/yasb/config.yaml`, `layouts/frame.qml`, `layouts/Popout.qml`, `layouts/FrameDrawer.qml`,
`layouts/FrameMenu.qml`; YASB 3 internals in `%LOCALAPPDATA%\Programs\YASB\core\qml\Yasb\{Bar,Common,Themes}` and the
compiled Python in `lib\library.zip` (`core/bar/*.pyc`, `core/utils/win32/app_bar.pyc`, `core/utils/win32/hotkeys.pyc`).
Python constants that are plain ints (e.g. `RECLAIM_DELAY_MS`, `HIDE_DELAY_MS`, `POLL_MS`, `SCREENSHOT_DELAY_MS`,
`QML_RELOAD_DELAY_MS`) could not be read from the .pyc strings; they are marked "unknown" below.

All sizes are Qt logical pixels (DIPs). Multiply by `dpi/96` of the monitor for physical pixels (see "DPI").

Measured live on this PC (1920x1080 @ 96 DPI, scale 1.0, YASB running, 2026-12-19) with EnumWindows/GetWindowRgn:

| bar | HWND rect (screen px) | size | window region (input mask), window coords |
|---|---|---|---|
| frame-left | (0,0)-(85,1080) | 85x1080 | `[0,0,85,37] [0,37,48,1043] [0,1043,85,1080]` |
| frame-top | (0,0)-(1920,10) | 1920x10 | none (whole window) |
| frame-right | (1873,0)-(1920,1080) | 47x1080 | `[0,0,47,37] [37,37,47,1043] [0,1043,47,1080]` |
| frame-bottom | (0,1070)-(1920,1080) | 1920x10 | none |

Work area after registration: `X=48 Y=10 W=1862 H=1060` (i.e. left 48, top 10, right 10, bottom 10 reserved).
All four windows: title `YasbBar`, class `Qt6121QWindowToolSaveBits`, style `0x96000000`
(WS_POPUP|WS_VISIBLE|WS_CLIPSIBLINGS|WS_CLIPCHILDREN), ex-style `0x08280088`
(WS_EX_NOACTIVATE|WS_EX_NOREDIRECTIONBITMAP|WS_EX_LAYERED|WS_EX_TOOLWINDOW|WS_EX_TOPMOST).

---

## 1. config.yaml -> four bars

| bar | edge | thickness | slots/widgets |
|---|---|---|---|
| frame-left | left | 48 | top: FrameKomorebiControl, FrameKomorebi, FrameTaskbar; center: FrameActiveWindow; bottom: FrameSystray, FrameStatus, FramePowerMenu, FrameClock |
| frame-top | top | 10 | center: FrameDashboard, FrameWallpaperSync, FrameWallpapers, FrameWelcome; right: FrameNotes |
| frame-right | right | 10 | top: FrameToasts; center: FrameOsd, FrameSession; bottom: FrameUtilities |
| frame-bottom | bottom | 10 | center: FrameLauncher |

Common to all four: `layout: frame`, `screens: [primary]`, `always_on_top: true`, `hide_on_fullscreen: true`,
`reserve_space: true`. No `auto_hide` (default `never`), no `margin`, no `length` (default `100%`), no `align`
(default center), no `backdrop`, no `animation` (YASB default; see 3.7). `theme: matugen`; `update_check: true`.
YASB's config schema (core/validation/bar.pyc) keys: `enabled, layout, theme, screens, edge, thickness, margin
{top,left,bottom,right}, length (int|'auto'|'N%'), align, reserve_space, always_on_top, hide_on_fullscreen,
auto_hide (never|always|maximized), backdrop, animation {type: none|fade|slide, duration}, widgets`.

`screens: ["*"]` puts the frame on every monitor (the welcome guide's "Screens" setting rewrites this line, see
FrameWelcome.md). Widgets that must run once (notification cards, OSD, wallpaper sync, welcome guide) check
`Qt.application.screens[0].name === bar.screenName`, i.e. "the primary screen", themselves.

## 2. Layout of one bar (Bar / BarBase / WidgetSlot)

`frame.qml` sets on `Bar`: `color: theme.colors.background`, `radius: 0`, `padding: 12`, `spacing: 14`.

- `BarBase.padding` 12 -> vertical bar: `topPadding = bottomPadding = 12`, `left/rightPadding = 0`;
  horizontal bar: `leftPadding = rightPadding = 12`, `top/bottomPadding = 0`.
- Background: a plain `Rectangle` filling the bar item, `color = theme.colors.background` (opaque), `border.width 0`.
- Content font: a `Control` whose `font = theme.bar.font` (Rubik 13 px) so every Label inherits it.
- Three slots (`Bar.qml`): vertical bar -> `top`, `center`, `bottom`; horizontal -> `left`, `center`, `right`.
  Every slot has `stretch: true`. Lengths along the bar (`sectionLengths`):
  ```
  available = barLength - startPadding - endPadding        // left bar: 1080 - 24 = 1056; top bar: 1920 - 24 = 1896
  lengths[i] = slot[i].contentLength
  flexible = slots sorted by contentLength ascending
  rest = available
  loop: share = rest / flexible.count
        if contentLength(longest flexible) <= share:
            whole = floor(share); remainder = round(rest - whole*count)
            each flexible slot gets whole (+1 for the first `remainder` slots, in the sorted order); stop
        else: that longest slot keeps its contentLength; rest -= it; drop it; repeat
  ```
  Slots are laid end-to-end: top at y=topPadding, center right after, bottom after that. Left bar normally 352/352/352.
- Inside a slot, widgets are stacked (Column for vertical, Row for horizontal) with `spacing 14`. Alignment offset of
  the stack: top/left slot 0; center slot `round(free/2)`; bottom/right slot `free` (free = slotLength - contentLength).
- Each widget is a Loader: on a vertical bar `width = slot.width (48)`, `height = ceil(implicitHeight)`; on a
  horizontal bar `width = ceil(implicitWidth)`, `height = slot.height`. Items with width or height 0 are skipped by
  Qt positioners (no spacing is added for them) - so the 0x0 widgets on the thin bars (FrameDashboard,
  FrameWallpaperSync, FrameWallpapers, FrameWelcome, FrameLauncher, ...) take no room.
- The widget's `bar` property is set to the bar at creation.
- While `Welcome.installingFonts` is true all three slots are `visible: false` (bar shows as empty colour).

## 3. Bar window (what YASB's Python does) and native equivalents

### 3.1 Window
- QQuickWindow, flags `Tool | FramelessWindowHint | WindowStaysOnTopHint`, title `YasbBar`, colour transparent.
- Window size: across = thickness + overhang, along = full screen length (length `100%`, no margin).
  The overhang (`edgeRadius` read by BarWindow) for a vertical frame bar = `frameWidth + cornerSpan` = 10 + 27 = **37**;
  horizontal bars 0. Left bar: window x 0..85, bar item at x 0..48. Right bar: window x 1873..1920, bar item at
  window x 37..47 (screen x 1910..1920).
- Input mask (`_update_mask`, uses "corners"): the bar rect plus the bounding rows of the two corner shapes,
  ceil'ed: see table at top. Everything else in the window is click-through (SetWindowRgn in Qt). Native: a
  layered/DirectComposition window per bar, `SetWindowRgn` with exactly those three rects (scaled by DPI), or
  WM_NCHITTEST returning HTTRANSPARENT outside them (HTTRANSPARENT only passes to same-thread windows - prefer the
  region, or WS_EX_TRANSPARENT is not usable because the bar needs input).
- Native flags to replicate: `WS_POPUP`, `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED`
  (or `WS_EX_NOREDIRECTIONBITMAP` + DirectComposition), no DWM shadow, not in Alt+Tab/taskbar.

### 3.2 App bar / reserve_space (core/utils/win32/app_bar.pyc `Win32AppBar`)
- `SHAppBarMessage(ABM_NEW)` with `uCallbackMessage = APPBAR_CALLBACK_MESSAGE` (registered message), then
  `ABM_QUERYPOS` / `ABM_SETPOS` with `uEdge` = ABE_LEFT/TOP/RIGHT/BOTTOM and `rc` = monitor rect with
  thickness `= thickness * devicePixelRatio` (physical) on that edge. Only the *thickness* (48/10) is reserved,
  NOT the 37 px overhang. Measured result: work area (48,10)-(1910,1070).
- Every bar covers its full edge (top/bottom are 1920 wide, left/right 1080 tall) - they overlap in the corners;
  the reserved rectangles are what Windows negotiates (order: left, top, right, bottom as in config).
- It also sets `WS_EX_NOACTIVATE | WS_EX_TOPMOST` via SetWindowLongPtr(GWL_EXSTYLE).
- `ABM_WINDOWPOSCHANGED` sent when the bar moves; `ABM_REMOVE` on close/reload.
- `AppBarManager` (core/bar/appbar.pyc): listens to the callback message:
  - `ABN_FULLSCREENAPP` (lParam = opening) -> `_handle_fullscreen`: when a full-screen app opens on the bar's monitor,
    bars with `hide_on_fullscreen` are hidden; shown again when it closes. Ignored when the foreground window's class
    is in `EXCLUDED_WINDOW_CLASSES = {Progman, WorkerW, CEFCLIENT, XamlWindow, Shell_TrayWnd,
    XamlExplorerHostIslandWindow, CEF-OSC-WIDGET}` or the foreground window belongs to YASB's own process.
    (Exact z-order handling ambiguous: the module imports both HWND_TOPMOST and HWND_BOTTOM; treat as hide/show.)
    Wallpaper Engine's own windows are WorkerW children, so they never trigger it.
  - `ABN_POSCHANGED` -> after `RECLAIM_DELAY_MS` (unknown, single-shot) re-sends QUERYPOS/SETPOS ("reclaim").
  - Registered window message `TaskbarCreated` (Explorer restart) -> re-registers every bar (remove + create).
- Native: same SHAppBarMessage sequence in Rust (`windows` crate, `Win32::UI::Shell`), handle the callback in the
  bar's wndproc; also handle `RegisterWindowMessageW("TaskbarCreated")`.

### 3.3 always_on_top
`WindowStaysOnTopHint` + WS_EX_TOPMOST; `SetWindowPos(HWND_TOPMOST, SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE)`.

### 3.4 Per-screen and monitor changes
`screens: [primary]` -> bar on `QGuiApplication.primaryScreen()`. BarManager re-creates all bars (actually
reloads the whole app) on screen added/removed/primary changed, and after `MONITOR_CHECK_DELAY_MS` when a screen's
geometry changes or display devices move. Native: handle `WM_DISPLAYCHANGE` / `WM_DPICHANGED` and rebuild.

### 3.5 DPI
YASB is Qt 6 (per-monitor DPI aware v2, fractional scale "PassThrough"). Every number in these specs is logical;
windows snap to whole physical pixels, which is why `frame.qml` has `tuck: 1` (the corner's base sits 1 px inside
the border bar so no hairline shows at 125%/150%). Native: per-monitor-v2 awareness, scale = GetDpiForWindow/96,
compute geometry in DIPs, round window rects to physical px, render with Direct2D at the window's DPI.

### 3.6 Hotkeys (`Hotkey { keys; screen }` in widgets)
`core/utils/win32/hotkeys.pyc`: `RegisterHotKey` on a dedicated thread (`GetMessageW` loop, `WM_HOTKEY`), modifiers
MOD_ALT/CONTROL/SHIFT/WIN (+MOD_NOREPEAT imported), parsed from strings like `alt+shift+u` (`win|windows|super|meta`,
`ctrl|control`, `alt`, `shift`; keys: letters, digits, f1-f24, `space tab enter return esc escape backspace delete del
insert ins home end pageup pgup pagedown pgdn left right up down pause capslock caps numlock scrolllock printscreen
prtsc numpad0-9 multiply add subtract decimal divide semicolon equal(s) comma minus period slash backquote grave
bracketleft backslash bracketright quote`). Exactly one non-modifier key. A failed registration only logs
("may be in use by another application"). `screen: "cursor"` dispatches to the bar on the monitor under the mouse
(also `primary`, `focused` window's monitor). Re-registered whenever bars (re)load. The theme's hotkeys come from
ThemeSettings (`launcherHotkey alt+space`, `wallpapersHotkey alt+shift+u`, `sessionHotkey alt+w`,
`dashboardHotkey ""`).

### 3.7 Bar show/hide animation, auto hide
- `BarAnimationManager`: config `animation.type` none|fade|slide (not set here -> YASB default; looks like `slide`
  with a default duration - unknown value). Fade uses opacity OutQuad (show) / InQuad (hide); slide moves the window
  in from off-screen along its edge. Only used when a bar shows/hides (startup, full-screen, auto-hide).
- Auto hide (menu toggle, runtime only - not written to config.yaml as far as can be seen): removes the app-bar
  reservation, creates an invisible `AutoHideZone` window (Tool|Frameless|StaysOnTop|DoesNotAcceptFocus,
  opacity ~0) along the screen edge; Enter on it shows the bar, leaving the bar starts `HIDE_DELAY_MS` (unknown)
  then hides unless the cursor is over the bar, one of its popups (transientParent) or the "safe zone" between the
  bar and the edge. Disabling restores `reserve_space`. Low priority for the port.

### 3.8 Theme loading / reload
- `theme: matugen` -> `themes/matugen.qml` (`Theme` object from `Yasb.Themes`). A `ConfigWatcher`
  (ReadDirectoryChangesW, recursive on `~/.config/yasb`) hashes changed files (MD5); `config.yaml` change ->
  full reload of bars; a changed `.qml` that a bar uses -> after `QML_RELOAD_DELAY_MS` (unknown, debounce) rebuild;
  **if only the theme file changed, the new Theme is swapped into the running bars in place** (no flicker, panels
  stay). Compile errors keep the old version and show an alert.
- Native: watch `themes/matugen.qml` (or better the matugen JSON, see Theme.md) and re-colour live.

### 3.9 Other bar behaviour
- Right-click on the bar but not on a widget opens `contextMenu` (FrameMenu). The window reports every press first
  (`pressedOnWidget = widgetAt(position)`), because Windows sends the context-menu request after release.
  Each widget Loader swallows the context menu request.
- Left/middle tap anywhere on the bar closes an open bar menu.
- `Component.onDestruction: popout.hide()`.

## 4. frame.qml corner shapes (the "frame" look)

Properties: `frameWidth 10`, `cornerRadius 18`, `smoothing 1`, `tuck 1`.
Derived: `cornerSpan = cornerRadius * (1 + 0.5*smoothing) = 27`; `edgeRadius = frameWidth + cornerSpan = 37`
(vertical bars only; 0 on horizontal bars, which draw nothing).
Drawn only on vertical bars (`visible: frame.vertical`) as one filled path, colour = bar colour, Qt
`Shape.CurveRenderer` (analytic antialiasing), no stroke.

```
t = frameWidth - tuck = 9;  reach = 37;  span = 27;  h = bar height (1080)
c = 0.5523 + 0.25*smoothing = 0.8023          // 0.5523 = circle control-point ratio
ease = span*(1 - c) = 5.338
overlap = 1
x = (edge == left) ? width : 0                // the bar's inner edge, bar-item coords; left bar: 48
s = (edge == left) ? +1 : -1                  // direction into the screen
hidden = x - s*overlap                        // 1 px back under the bar to avoid a seam
top corner:    M hidden,0  L x+s*reach,0  L x+s*reach,t  L x+s*span,t
               C x+s*ease,t  x,t+ease  x,t+span   L hidden,t+span  Z
bottom corner: same mirrored: y -> h - y
```
Left bar, concrete (window coords): top `M47,0 L85,0 L85,9 L75,9 C53.338,9 48,14.338 48,36 L47,36 Z`;
bottom `M47,1080 L85,1080 L85,1071 L75,1071 C53.338,1071 48,1065.662 48,1044 L47,1044 Z`.
Right bar (bar-item coords, item starts at window x 37): top `M1,0 L-37,0 L-37,9 L-27,9 C-5.338,9 0,14.338 0,36 L1,36 Z`.
So each corner = a 9 px strip lying on top of the 10 px border bar from the bar's inner edge to 37 px into the screen,
plus a concave "squircle" fillet (cubic, not a circular arc) from (inner edge + 27, y 9) to (inner edge, y 36).
The top/bottom border bars (10 px) are plain rectangles. Visually: a continuous frame whose inner corners are
smooth 27-px eased curves.

Native: Direct2D path geometry (`ID2D1PathGeometry`, `AddBezier`) filled with the bar colour; antialias mode
per-primitive. Draw in the bar window's overhang area; the rest of the overhang is fully transparent (premultiplied
alpha 0).

### Pointer tracking (`pointerAlong`, `lastOpened`)
A `HoverHandler` on the bar item (bar rect only, not the overhang):
- on every move: `popout.hoveredWidget = popoutWidgetAt(scenePos)` and `pointerAlong = global y` (vertical bar) or
  `global x` (horizontal); on leave both reset (`null` / `NaN`).
- `popoutWidgetAt`: for each slot, each visible widget Loader containing the point: if the widget lists
  `popoutParts` (items with their own `popout`), return the visible part containing the point; else return the
  widget if it has a `popout` Component; else null.
- `lastOpened`: the FrameDrawer of this bar opened last (set by `FrameDrawer.open` when `barHoldsOpen`).

---

## 5. Popout.qml - the shared hover panel of a bar

One `PopupWindow` per bar, shared by every widget that declares `property Component popout`. It grows out of the
bar's inner edge beside the hovered widget, slides/resizes when the hovered widget changes (old contents fade out,
new fade in), and squashes/stretches with a spring while moving.

### 5.1 Parameters
| name | value |
|---|---|
| fillet (concave curve into bar) | 18 |
| cornerRadius (outer corners) | 24 |
| padding around contents | 16 |
| spatialDuration | 500 ms |
| spatialCurve | cubic-bezier(0.38, 1.21, 0.22, 1.0) (overshoots: max y ~1.014 at t~0.74) |
| fadeInDuration / curve | 300 ms, cubic-bezier(0.34, 0.88, 0.34, 1.0) |
| fadeOutDuration / curve | 200 ms, cubic-bezier(0.34, 0.80, 0.34, 1.0) |
| spring stiffness / damping | 200 / 16 |
| stretchScale / maxStretch | 0.000015 / 0.35 |
| closeDelay | 80 ms |
| hoverMargin | 16 px |
| shadow | black, opacity 0.5, shadowBlur 0.8 x blurMax 24 (=> ~19 px blur radius), offset 0,0 |
| fill | `bar.color` (theme.colors.background, opaque) |

Qt `Easing.BezierSpline [x1,y1,x2,y2,1,1]` == CSS `cubic-bezier(x1,y1,x2,y2)`; solve x(t)=progress for t, return y(t).

### 5.2 Window
- Flags: `Tool | Frameless | WindowStaysOnTopHint | NoDropShadowWindowHint`, plus `WindowDoesNotAcceptFocus`
  unless the shown widget has `takesFocus === true` (then `requestActivate()` once open, re-checked when
  `takesFocus` changes - e.g. the network flyout's password field). `transientParent: null`. Transparent.
- Geometry (`place()`): across the bar the window is `reserved` wide; along the bar it is the bar's whole length:
  - left bar: `x = round(bar.globalX + bar.width)` (=48), `y = round(bar.globalY)` (=0), `w = ceil(reserved)`,
    `h = ceil(bar.height)` (=1080).
  - right bar: `x = round(bar.globalX) - across`; top: `x = bar.globalX, y = round(bar.globalY + bar.height)`,
    `w = ceil(bar.width)`, `h = across`; bottom: `y = round(bar.globalY) - across`.
- `reserved = ceil(targetDepth * 1.15)` (room for overshoot + spring); it only ever grows while open
  (`max(reserved, reserveFor(targetDepth))` on widget switch or content growth), reset to 0 on hide. The native
  window therefore never moves/resizes during animation.
- **Important behaviour:** the whole transparent window takes mouse input. A press anywhere in it outside the
  panel body closes the panel (MouseArea). So while a popout is open, a strip `reserved` px wide along the entire
  bar blocks clicks to apps underneath (first click only closes the panel).
- Hide trick: after the exit animation finishes, `framesUntilHidden = 2`; two more frames are rendered (empty) before
  `hide()`, because Windows re-shows a window's last frame when it reappears. Native: clear the surface and present
  before `ShowWindow(SW_HIDE)`.
- On hide YASB releases the scene graph/GPU memory (`GraphicsMemory`). Native: may release D2D device/surface.
- If the bar window becomes invisible (full-screen hide), `finishHiding()` immediately.

### 5.3 Geometry of the panel (in window coordinates)
```
frontItem = contents of the front Loader
targetDepth  = (vertical ? frontItem.implicitWidth  : frontItem.implicitHeight) + 2*padding
targetLength = (vertical ? frontItem.implicitHeight : frontItem.implicitWidth)  + 2*padding
widgetCenter = centre of the hovered widget along the bar, in bar coords
targetStart = clamp(widgetCenter - targetLength/2, fillet, barLength - targetLength - fillet)
              (if the widget was destroyed: keptStart, the last valid targetStart)
depth/length/start = targetDepth/targetLength/targetStart, animated (Behavior, 500 ms spatialCurve) only while
                     visible; on first open they jump.
shownDepth = max(0, depth * reveal)
```
"along" = window y on a vertical bar, x on a horizontal one; "across" = distance from the bar edge into the screen.

Outline (`outline()`), with `d = shownDepth, s = start, l = length, f = fillet (18), c = min(cornerRadius 24, l/2),
reach = f + c`:
- Deep (`d >= reach`): start on the bar edge at along `s - f`; concave arc radius f (centre `(s - f, across f)`) to
  `(s, f)`; straight to `(s, d - c)`; convex arc radius c (centre `(s + c, d - c)`) to `(s + c, d)`; straight to
  `(s + l - c, d)`; convex arc to `(s + l, d - c)`; straight to `(s + l, f)`; concave arc radius f to `(s + l + f, 0)`;
  close along the bar edge.
- Shallow (`d < reach`, during grow/shrink): a "mound". `run = sqrt(reach^2 - (reach - d)^2)`; the concave arc
  centre is at `(s + c - run, f)` and the convex arc centre at `(s + c, d - c)`; they are exactly `reach` apart, so
  the two arcs meet tangentially at `along = s + c - run + run*f/reach`, `across = f + (d - c - f)*f/reach`.
  Path: start `(s + c - run, 0)` -> concave arc r=f to the meeting point -> convex arc r=c to `(s + c, d)` -> line to
  `(s + l - c, d)` -> mirrored at the other end -> close. Both radii stay constant at every depth.
- SVG arc flags in the QML depend on edge (`mirrored = edge right or top`, sweep flipped); natively just compute the
  arc centres above and emit `ID2D1GeometrySink::AddArc` with the right sweep direction (concave = counter to
  convex).
- The outline extends `f` px beyond the panel along the bar on each side; that is why start is clamped to >= fillet.

### 5.4 Body / contents
- `body` rect: vertical bar: `x = 0` (left) or `width - shownDepth` (right), `y = start`, `w = shownDepth`,
  `h = length`; horizontal: `x = start`, `y = 0` (top) or `height - shownDepth` (bottom). `clip: true`.
- Two Loaders A/B (front/back). Each is anchored at the body's **outer** edge (left bar: right edge; right bar: left;
  top bar: bottom; bottom bar: top) with 16 px margin and centred along the bar. So as the body grows the contents
  slide out from behind the bar (clipped), rather than fading in place.
- Opacity: front = `incoming * contentsShown`, back = `outgoing * contentsShown`; `visible: opacity > 0`.
- Whole panel item (shape + body) gets the spring `deform` matrix:
  `sx, sy` = (vertical ? acrossScale, alongScale : alongScale, acrossScale); origin `x0 = left?0:width` (vertical) or
  `start + length/2` (horizontal); `y0 = start + length/2` (vertical) or `top?0:height`. Matrix
  `[sx 0 0 x0(1-sx); 0 sy 0 y0(1-sy)]` - i.e. scale across from the bar edge and along from the panel centre.
  Native: D2D transform `Matrix3x2::scale(sx, sy, origin)` applied to geometry + content rendering.
- Shadow: `MultiEffect` on the Shape layer: `shadowColor #000000, shadowOpacity 0.5, shadowBlur 0.8, blurMax 24`,
  no offset. The shadow is clipped by the window (so it shows only on the screen side and along the panel ends,
  never on the bar). Native: D2D `Shadow` effect (`CLSID_D2D1Shadow`) on the filled geometry, standard deviation
  ~ 6-10 DIP (MultiEffect's blur is a multi-level approximation; tune visually against YASB; ambiguous), opacity 0.5,
  composited under the fill.

### 5.5 Open / close logic
State: `hoveredWidget` (set by the bar), `pointerOnPanel`, `held` (`widget.keepOpen === true`), `barHolds`.

```
barHolds = visible && !exit.running && bar.pointerAlong is a number
           && (pointerAlong - windowAlongOrigin) in [start - 16, start + length + 16]
refresh():   if hoveredWidget            -> open(hoveredWidget)
             elif pointerOnPanel || held || barHolds -> closeTimer.stop()
             elif visible                -> closeTimer.restart()  (80 ms)
closeTimer:  close() only if still !hoveredWidget && !pointerOnPanel && !held && !barHolds
refresh() runs on: hoveredWidget change, barHolds change, pointerOnPanel change, held -> false.
```
- **No open delay**: hovering a popout widget opens immediately.
- `pointerOnPanel`: a HoverHandler over the whole window (enabled while visible and not in the 2 hide frames);
  true when the pointer is inside the panel at its **full target size** (`along in [start-16, start+length+16]`,
  `across <= depth + 16`) - so a quick move off the bar lands on a still-growing panel. Once `exit` is running it is
  forced false ("once it starts closing it finishes").
- `open(target)`:
  - stops closeTimer, exit, hideContents; `framesUntilHidden = 0`.
  - not visible: front = A, B cleared, A = target.popout, `widget = target`, incoming 1, outgoing 0,
    `reserved = reserveFor(targetDepth)`, `place()`, `show()`.
  - visible and target differs: load target.popout into the back loader and swap front/back; `widget = target`;
    `reserved = max(reserved, reserveFor(targetDepth))`; `outgoing = incoming; incoming = 0`; restart fadeIn
    (incoming -> 1, 300 ms fadeInCurve) and fadeOut (outgoing -> 0, 200 ms fadeOutCurve; on finish unload back).
    depth/length/start animate to the new targets (500 ms spatialCurve, from current values).
  - if `reveal < 1` and enter not running: `enter` (reveal -> 1, 500 ms spatialCurve).
  - if `contentsShown < 1` and showContents not running: showContents (-> 1, 300 ms fadeInCurve).
- `close()`: if visible and not already exiting: stop closeTimer/enter/showContents; start `exit` (reveal -> 0,
  500 ms spatialCurve - the overshoot makes it dip below 0 near the end, clamped by max(0, ...)) and hideContents
  (contentsShown -> 0, 200 ms fadeOutCurve). On exit finished -> 2 frames -> `finishHiding()`: hide, stop fades,
  reveal 0, contentsShown 0, unload both loaders, widget null, reserved 0, reset spring.
- The widget being destroyed while shown -> `close()` where it is (keptStart).
- A press in the window outside `body` -> `close()`. There is **no Escape handling** in Popout (focus is not taken).
- No click is needed anywhere; Popout is hover-only.

### 5.6 Spring (runs every frame while visible, `FrameAnimation`, dt in seconds)
```
center = (start + length/2, shownDepth/2)
first frame: remember center, return
moved = center - lastCenter; lastCenter = center
if dt > 0.1 or dt < 0.001: return
vAlong = moved.x/dt; vAcross = moved.y/dt; speed = hypot(vAlong, vAcross)
if !springActive: if speed < 5 return else springActive = true
alongTarget = acrossTarget = 1
if speed > 5:
    stretch = 1 + min(speed*0.000015, 0.35); squash = 1/stretch
    cos2 = (vAlong/speed)^2; sin2 = (vAcross/speed)^2
    alongTarget  = stretch*cos2 + squash*sin2
    acrossTarget = stretch*sin2 + squash*cos2
invDamp = 1/(1 + 16*dt)
alongVelocity  = (alongVelocity  - 200*(alongScale  - alongTarget)*dt)*invDamp
acrossVelocity = (acrossVelocity - 200*(acrossScale - acrossTarget)*dt)*invDamp
alongScale += alongVelocity*dt; acrossScale += acrossVelocity*dt
settle when |scale-1| < 0.002, |velocity| < 0.002 (both axes) and speed < 5: snap to 1, springActive = false
```
Note the depth growth during open also counts as motion across (center.y = shownDepth/2). Effect is subtle
(2000 px/s -> 3 % stretch).

### 5.7 Native port notes
- One layered (premultiplied alpha) or DirectComposition window per bar, positioned as above, WS_EX_TOOLWINDOW |
  WS_EX_TOPMOST | WS_EX_NOACTIVATE (drop NOACTIVATE + SetForegroundWindow when a widget takes focus).
- Drive animation with a vsync-ish timer (DwmFlush or `IDCompositionDevice` commit loop / 60-144 Hz
  `CreateWaitableTimerEx` high-resolution) while any animation or the spring is active; idle otherwise.
- Hover detection: the bar windows don't get mouse-leave reliably once the pointer moves to the popout window;
  track globally (TrackMouseEvent on both windows, or a 16 ms GetCursorPos poll while a panel is open) and feed
  `pointerAlong`, `hoveredWidget`, `pointerOnPanel` from cursor position + geometry, exactly as in 5.5.
- Content transitions need two independently rendered content layers (front/back) with their own opacity.

---

## 6. FrameDrawer.qml - panels a widget opens itself

`FrameDrawer { bar: ...; SomeItem {} }`. Same visual family as Popout, but owned by one widget, opened by the widget
(hover zone, click, hotkey), can be "pinned" (keyboard focus), and has its own window sized to the panel.

### 6.1 Parameters
| name | value |
|---|---|
| align | `center` (default), `start` (top/left), `end` (bottom/right) |
| endMargin | 40 (gap to the bar's end for start/end alignment) |
| fillet / cornerRadius / padding | 18 / 24 / 16 |
| spatialDuration | 450 ms, curve cubic-bezier(0.38, 1.21, 0.22, 1.0) |
| fadeDuration | 220 ms |
| enter | reveal 0->1 450 ms spatialCurve; contentsShown 0->1 220 ms cubic-bezier(0.2, 0, 0, 1) - parallel |
| exit | reveal ->0 in 450*0.55 = **247.5 ms**, cubic-bezier(0.05, 0.7, 0.1, 1); contentsShown ->0 in 220*0.6 = **132 ms**, same curve - parallel |
| panelColor | `bar.color` |
| keepOpen | false (set by the widget, e.g. while the pointer is on its stretch of the bar) |
| closeDelay | 80 ms |
| hoverMargin | 16 |
| barHoldsOpen | true (false for panels not opened by hovering the bar, e.g. notification cards) |
| shadow | identical to Popout (black, 0.5, blur 0.8 x 24) |

### 6.2 Sizing and window placement
```
item = first child of the drawer (the content)
contentAlong  = vertical ? item.implicitHeight : item.implicitWidth
contentAcross = vertical ? item.implicitWidth  : item.implicitHeight
targetDepth = contentAcross + 2*padding;  length = contentAlong + 2*padding
shownDepth = max(0, targetDepth*reveal)
place():  along  = ceil(length + 2*fillet)
          across = ceil(targetDepth*1.15)
          start  = align=="start" ? endMargin - fillet               (= 22)
                 : align=="end"   ? barLength - endMargin + fillet - along
                 :                  (barLength - along)/2
          left bar:   x = round(barGX + bar.width), y = round(barGY + start), w = across, h = along
          right bar:  x = round(barGX) - across,    y = round(barGY + start)
          top bar:    x = round(barGX + start),     y = round(barGY + bar.height), w = along, h = across
          bottom bar: x = round(barGX + start),     y = round(barGY) - across
```
`place()` runs on open and whenever `length` or `targetDepth` change while visible (content that grows, e.g.
a toast list, moves/resizes the native window - unlike Popout).
The panel inside the window always starts at along = `fillet` (18) and runs `length`; outline identical to 5.3
with `s = fillet`. Body: `x = edge==right ? width - shownDepth : vertical ? 0 : fillet`, `y = edge==bottom ? height -
shownDepth : vertical ? fillet : 0`, `w/h = shownDepth x length` (swapped for horizontal), clip. Content holder sits
at the body's outer side with 16 px padding (left edge: `x = body.width - 16 - contentWidth`; top edge:
`y = body.height - 16 - contentHeight`; otherwise 16), `opacity = contentsShown`.
No spring/deform in FrameDrawer.

### 6.3 Open / close
- `open(pin)`: stop closeTimer; if `barHoldsOpen` set `bar.lastOpened = this`. If already shown: a pin upgrades a
  hovered drawer to pinned (`pinned = true`, `requestActivate()`, focus contents) - a hover never un-pins; return.
  Else: `pinned = pin`, stop exit, `framesUntilHidden = 0`, `place()`, `show()`, `raise()`, if pin
  `requestActivate()` + `takeFocus()`; start `enter`.
- `toggle()`: shown ? close() : open(true).
- `close()`: if visible and not exiting: stop enter, start exit; on finish 2 frames then `hide()`, reveal 0,
  contentsShown 0.
- `shown = visible && !exit.running`.
- Window flags: `Tool | Frameless | StaysOnTop | NoDropShadow`, plus `WindowDoesNotAcceptFocus` when not pinned.
- Hover-opened (not pinned): `release()` -> restart closeTimer (80 ms) when the pointer leaves the panel (+16 margin),
  when `keepOpen` turns false, or when `barHolds` turns false. closeTimer closes only if `!pinned && !keepOpen &&
  !pointerOnPanel && !barHolds`.
- `barHolds = barHoldsOpen && shown && bar.lastOpened === this && pointerAlong in [windowAlong + fillet - 16,
  windowAlong + fillet + length + 16]` - the pointer anywhere across the bar beside the panel keeps it, but only for
  the drawer opened last on that bar (so a long panel overlapping another widget's stretch lets go when that one opens).
- `pointerOnPanel` as Popout (full target size, +16 margin; false once exiting).
- Pinned: closes on window deactivation (`onActiveChanged: !active && visible && pinned -> close()`), on Escape
  (the holder's `Keys.onEscapePressed`, reached when the content doesn't consume Escape), or on a press in the window
  outside the body. Pinned drawers do not auto-close on hover-out.
- Any press in the window outside the body closes (pinned or not).

---

## 7. FrameMenu.qml - right-click menu

Opened by `BarBase.openContextMenu(position)` for a right-click on the bar outside any widget; `position` = click in
global coords; `area` = the screen's full virtual rect (`Screen.virtualX/Y`, `Screen.width/height` - not the work
area). The previous menu is closed first.

### 7.1 Window and placement
- Own PopupWindow: `Tool | Frameless | StaysOnTop | NoDropShadow`, transparent, **activatable**:
  `Component.onCompleted: show(); requestActivate(); menu.open()`. Losing activation -> close; closed -> destroyed.
- `menuX = clamp(edge==right ? pos.x - menuWidth : pos.x, area.x, area.x + area.w - menuWidth)`;
  `menuY = clamp(edge==bottom ? pos.y - menuHeight : pos.y, area.y, area.y + area.h - menuHeight)`.
  Window = exactly the menu rect (insets are 0).
- Left/middle click on the bar closes it; Escape closes (Qt Menu default closePolicy); Up/Down/Enter navigate.

### 7.2 Look (FluentWinUI3 Menu/MenuItem metrics + FrameMenu overrides)
- Menu: padding 5 all sides; items in a ListView with `spacing 4`; background replaced by a Rectangle:
  `implicitWidth 200`, `radius = theme.menu.radius (8)`, `color = theme.menu.background (= colors.background)`,
  1 px border `theme.menu.border (= colors.border)`. No shadow.
- Width = max(200, widest item + 10) -> **210** with these labels (items 200 wide). Height for 8 items + 2 separators:
  `5 + 8*30 + 2*5 + 9*4 + 5 = 296`.
- Font: `theme.menu.font` = Rubik, 12 px, normal weight; text colour `palette.text = theme.colors.text`.
- MenuItem (ActionItem): height 30 (background implicitHeight), `leftPadding = max(34, iconSize + 18) = 34`,
  `rightPadding 12`, `topPadding/bottomPadding 3`; text left-aligned, vertically centred.
  Icon: Material Symbols Rounded (theme.bar.iconFont family, weight 400, default axes), **14 px**, at x = 10,
  vertically centred, colour = text.
  Hover/keyboard highlight: rect radius 4 filling the item, colour white alpha 0.0605 (Windows dark app mode) /
  black 0.0373 (light); pressed: white 0.0419 / black 0.0241. Mode follows Windows' app theme
  (`Application.styleHints.colorScheme`), not the matugen theme.
- MenuSeparator: vertical padding 2, line 1 px high (188 wide implicit, stretched to item width 200), colour
  `#15FFFFFF` dark / `#0F000000` light -> total 5 px.
- Enter animation: opacity 0 -> 1, `theme.menu.openDuration` = **150 ms**, cubic-bezier(0.2, 0, 0, 1). (Replaces the
  Fluent "grow from 33 % height" transition.) No exit animation (window just closes).

### 7.3 Items (top to bottom)
| glyph (Material Symbols) | codepoint | label | action |
|---|---|---|---|
| `monitoring` | U+F190 | Task Manager | run `taskmgr` |
| `screenshot_region` | U+F7D2 | Take Screenshot | `bar.context.screenshot()`: after `SCREENSHOT_DELAY_MS` (unknown, lets the menu vanish) grabs the screen area of **this bar window** (± `SCREENSHOT_MARGIN`, unknown) and saves `%USERPROFILE%\Pictures\YASB_Screenshots\yasb_bar_<bar>_%Y%m%d_%H%M%S.png` (folder created) |
| separator | | | |
| `waving_hand` | U+E766 | Welcome Guide | `Welcome.openRequested("guide")` |
| `settings` | U+E8B8 | Theme Settings | `Welcome.openRequested("settings")` |
| `new_releases` | U+E031 (glyph named `verified`) | What's New | `Welcome.openRequested("changes")` |
| separator | | | |
| `keep_off` / `keep` | U+E017 / U+E6AA | "Enable Auto Hide" (when off, glyph keep_off) / "Disable Auto Hide" (when on, glyph keep) | toggle `bar.context.autoHide` (3.7) |
| `refresh` | U+E5D5 | Reload Bar | `context.reload()` = YASB `reload_application` (restarts everything) |
| `close` | U+E14C (= U+E5CD) | Exit | `context.exit()` = quit YASB |

Codepoints were read from the installed `MaterialSymbolsRounded.ttf` (post/cmap tables). With DirectWrite the ligature
name itself (e.g. the text "monitoring") renders the icon too, since `liga` is on by default; using the codepoint is
more robust. For the native app: "Reload Bar" -> restart the bar process/rebuild windows; "Exit" -> quit;
"Welcome Guide/Theme Settings/What's New" -> open the native guide window on that page (see FrameWelcome.md).

## 8. Ambiguities
- Python int constants (reclaim delay, hide delay, screenshot delay/margin, QML reload debounce, default bar
  animation duration) are not recoverable from the .pyc strings.
- Exact fullscreen handling (hide vs. HWND_BOTTOM) - treat as hide/show.
- MultiEffect blur -> Gaussian sigma mapping is approximate.
- Whether auto-hide toggled from the menu persists across restarts (looks runtime-only).
