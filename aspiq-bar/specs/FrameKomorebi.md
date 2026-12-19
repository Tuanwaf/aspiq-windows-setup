# FrameKomorebi — reimplementation spec

Source: `C:\Users\Aspiq\.config\yasb\widgets\FrameKomorebi\FrameKomorebi.qml` (346 lines). Theme: `themes\matugen.qml`.

## 1. Purpose and placement

* Workspace indicator as **pills**: the workspace shown on this monitor is a long accent pill (which grows to hold the
  icons of its windows), workspaces with windows are short pills, empty ones are dots (same size as short pills here).
  Click a pill → switch workspace; click an icon in the active pill → focus that window; scroll → previous/next.
* Source priority: **komorebi** → else **GlazeWM/LeopardWM** (websocket `ws://localhost:6123`) → else **Windows
  virtual desktops** (if the `virtualDesktops` setting is on) → else hidden (`offlineLabel` is "").
* Bar: `frame-left` (edge `left`, 48 px thick). Slot: **top**, second widget (after FrameKomorebiControl, before
  FrameTaskbar). Bar context: vertical → `topPadding 12`, slot spacing **14** between widgets, every widget box is
  48 px wide × `ceil(implicitHeight)`.
* No popout (no `popout` property), so hovering it does not open the shared panel.

## 2. Bar visual

### Properties (all defaults used as-is; config.yaml passes no options)
| property | value |
|---|---|
| `activeLength` | 32 |
| `populatedLength` | 12 |
| `emptyLength` | 12 |
| `pillThickness` | 12 |
| `showAppIcons` | settings `workspaceIcons` (currently **true**) |
| `iconSize` | 16 |
| `iconSpacing` | 6 |
| `iconPadding` | 2 |
| `iconEndPadding` | 8 |
| `activeThickness` | showAppIcons ? 16 + 2×2 = **20** : 12 |
| `spacing` | 6 |
| `crossPadding` | 6 |
| `pressScale` | 0.85 |
| `animationDuration` | 320 |
| `hideEmptyWorkspaces` | settings `hideEmptyWorkspaces` (currently **true**) |
| `maxIcons` | 0 (no limit) |
| `hideDuplicates` | false |
| `enableScrollSwitching` | true |
| `reverseScrollDirection` | false |
| `tooltip` | **false** (tooltip code exists but is off) |
| `offlineLabel` | "" |

### Colors (theme tokens)
* Container: `card` (current ≈ `#162D46` = background `#204165` darkened ×1.45 in HSV value).
* Active pill: `accent` (≈ `#DEE5ED`); active + hovered: `Qt.lighter(accent, 1.2)` (with this near-white accent it
  saturates to ≈ `#FFFFFF`; compute as HSV value ×1.2, and when value overflows 1.0 reduce saturation by the overflow,
  as Qt does).
* Non-active hovered: `accent`.
* Populated: `accent` @ alpha **0.85**.
* Empty: `border` (= text color @ alpha **0.16**).

### Geometry (vertical bar; port the horizontal branch only if you need it)
Structure: container rounded rect behind a vertical Flow of pills; the Flow is horizontally centered in the 48 px
widget box, top-aligned (widget `implicitHeight = pills.implicitHeight`, `implicitWidth = pills.implicitWidth`).

* Flow padding: top = bottom = `crossPadding − spacing/2` = **3**; left = right = 0.
* Each pill (button) for workspace `w`:
  * `active = w.index === activeIndex`
  * `icons = active && showAppIcons ? (w.icons ?? []) : []`
  * `iconExtent = icons.length == 0 ? 0 : n*16 + (n−1)*6 + 2*8`
  * `length = active ? max(32, iconExtent) : 12` (populated/empty both 12)
  * `thickness = active ? 20 : 12`
  * `crossInset = 6 + (20 − thickness)/2` → 6 for active, 10 for others
  * button padding: left = right = crossInset; top = bottom = spacing/2 = **3**
  * → every button is **32 px wide** (6+20+6 or 10+12+10); its height is `length + 6`.
  * visible: `!hideEmptyWorkspaces || active || w.populated` (invisible pills take no space).
* Pill body (content rect): `width = thickness`, `height = length`, `radius = min(w, h)/2` (full capsule / circle),
  `clip: true`, color per state below, `scale = pressed ? 0.85 : 1` (around its centre).
* Container: fills the Flow's box (32 px wide × total Flow height), `radius = min(width, height)/2`, color `card`.
  Centered: x = (48 − 32)/2 = **8** within the widget box.
* Total widget height = 3 + Σ(visible pill length + 6) + 3.
  Example right now (5 workspaces, only I populated & active, 1 window): pill length max(32, 16+0+16 = 32) = 32 →
  height 3 + 38 + 3 = **44**, container 32 × 44, radius 16.
  With 3 windows on the active workspace: iconExtent = 48 + 12 + 16 = 76 → length 76.

### Icons inside the active pill
* A vertical Flow centered in the pill body, spacing 6; each icon 16×16 (decoded at 16×16, smooth, async load).
* Flow opacity: 1 if the pill has icons else 0, animated (see below). The pill clips its icons, so while it's growing
  the icons are cut by the capsule shape.
* Icon source: the window's icon (YASB `IconService` image provider URL). Each icon item is
  `{hwnd, title, source}`.

### Animations (all disabled if `animationDuration` = 0)
| property | duration | easing |
|---|---|---|
| pill body width & height (implicitWidth/implicitHeight) | 320 ms | cubic-bezier(0.42, 1.67, 0.21, 0.9) — overshoots |
| pill color | 192 ms (320 × 0.6) | cubic-bezier(0.2, 0, 0, 1) |
| pill scale (press) | 140 ms | cubic-bezier(0.2, 0, 0, 1) |
| icon Flow opacity | 320 ms | cubic-bezier(0.2, 0, 0, 1) |

Because the button's size follows the animated body size, the Flow reflows every frame: neighbours slide, and the
container (anchored to the Flow) grows/shrinks with the overshoot too. The cross-axis (thickness 12 ↔ 20) also
animates with the overshoot curve. Pills appearing/disappearing via `visible` (hideEmpty) are **not** animated — they
pop in/out instantly (only the active pill's size change animates).

### States
* hover (per pill): pointing-hand cursor; color → active ? lighter(accent) : accent.
* pressed: scale 0.85.
* active: accent, long, thick, icons.
* No disabled state.

## 3. Popout / panel / tooltip
None. Tooltip support exists but `tooltip: false`. (If enabled: shown after 400 ms, text = workspace name or
`index+1`, placed 6 px right of the pill on a left bar, vertically centered; not shown while pressed.)

## 4. Interactions

| input | action |
|---|---|
| left click on a pill | `switchTo(w.index)` |
| left click on an icon in the active pill | focus that window (`TaskbarApps.focus(hwnd)`); the pill's own click also fires but is a no-op because it's already active |
| mouse wheel / touchpad over the widget | accumulate `angleDelta.y` (or `.x` if y is 0); when `|sum| ≥ 120`: positive (wheel **up**) → previous workspace, negative (**down**) → next, wrapping; then reset sum to 0. `next = (activeIndex + (delta > 0 ? count−1 : 1)) % count`, `count` = all workspaces (including hidden empty ones). Only if `activeIndex >= 0`. |
| right click | nothing (bar menu suppressed by slot) |

`switchTo(index)`:
1. if `index === activeIndex` → return.
2. `switchingTo = index`; restart a **1500 ms** one-shot timeout that resets `switchingTo = -1`.
3. komorebi: `komorebic focus-monitor-workspace <monitorIndex> <index>` (YASB `KomorebiClient.activate_workspace`,
   spawned hidden, not awaited).
   GlazeWM: websocket command to focus workspace by name (`workspaces[index].id` = GlazeWM workspace name).
   Virtual desktops: switch to desktop `index + 1`.
* Optimistic UI: `activeIndex` = index of the workspace matching `switchingTo` while `switchingTo >= 0`, else the one
  with `active`. So the clicked pill stretches immediately. When new workspace data arrives and
  `workspaces[switchingTo].active` is true (or disconnected) → `switchingTo = -1`. If the WM never switches, the
  1500 ms timeout restores the real active pill.
* Scroll uses `activeIndex` (including the pending target), so fast multi-notch scrolling advances one per notch.

## 5. Data sources

### komorebi (primary) — YASB `KomorebiWorkspacesModel`
* Constructed with `screenName = bar.screenName` and `appIcons = {enabledActive: showAppIcons, maxIcons: 0, hideDuplicates: false}`.
* Mechanism (YASB `core/services/komorebi`): one shared subscription — creates named pipe `\\.\pipe\yasbc-<uuid>`
  (message mode, overlapped), runs `komorebic subscribe-pipe <name>`, reads JSON messages `{event, state}`; initial
  `komorebic state`; retries every 2 s while komorebi isn't running; reconnects after `ERROR_BROKEN_PIPE`.
* Workspace list = `state.monitors.elements[monitorIndex].workspaces.elements`, in order. Per workspace:
  * `index` (0-based), `name` (komorebi `name`, here `I`..`V`; fallback label `index+1`),
  * `active` = index == that monitor's `workspaces.focused` (per monitor — not the globally focused monitor),
  * `populated` = has any window (containers' windows, monocle, maximized, floating),
  * `icons` (active workspace only, because only `enabledActive` is set): one entry per unique window hwnd
    (containers' windows in container order, then monocle/maximized/floating — exact order ambiguous), each
    `{hwnd, title, source}`.
* Monitor matching: bar's monitor → komorebi monitor whose `name` equals the GDI device name (`DISPLAY1` here, from
  `GetMonitorInfoW` `szDevice` = `\\.\DISPLAY1`).

**Rust:** reuse the same pipe subscription as FrameKomorebiControl (one subscriber for both widgets; project already
has `src\komorebi.rs`). Switch with `komorebic focus-monitor-workspace <m> <w>` (hidden, `CREATE_NO_WINDOW`).
Window icons: `SendMessageTimeoutW(hwnd, WM_GETICON, ICON_SMALL2/ICON_SMALL/ICON_BIG)` → fallback
`GetClassLongPtrW(GCLP_HICONSM/GCLP_HICON)` → fallback exe icon via `SHGetFileInfoW`/`ExtractIconExW` of
`QueryFullProcessImageNameW`; UWP (`ApplicationFrameHost.exe`) → resolve AUMID via
`SHGetPropertyStoreForWindow` (`PKEY_AppUserModel_ID`) and load the package logo (`IShellItemImageFactory` on
`shell:AppsFolder\<AUMID>` is the easiest). Convert HICON → D2D bitmap (`IWICImagingFactory::CreateBitmapFromHICON`).
Cache by hwnd.

### Focusing a window (`TaskbarApps.focus(hwnd)`)
YASB `window_actions.set_foreground`: `ShowWindowAsync(SW_RESTORE)` if iconic, `AttachThreadInput` trick +
`SetForegroundWindow`. Rust: same (or send a dummy `Alt` via `SendInput` before `SetForegroundWindow`, but
`AttachThreadInput` matches YASB). Note: komorebi may also be told `komorebic focus-window`-style; YASB doesn't.

### GlazeWM / LeopardWM (fallback, only while komorebi isn't connected)
`GlazewmWorkspaceList` (loaded only when komorebi isn't connected; retries connecting every 4 s): websocket
`ws://localhost:6123`; maps `{displayName||name, name(id), displayed(active), windowCount>0, icons}`.
Not used on this machine; optional for the port.

### Windows virtual desktops (fallback when no WM runs and setting `virtualDesktops` = true)
YASB `VirtualDesktops` (`core/services/windows_desktops`, undocumented `IVirtualDesktopManagerInternal` COM with
per-build interface GUIDs + notification service): `desktops[{number (1-based), name, populated}]`, `current`,
`switchTo(number)`. Icons for the current desktop come from `TaskbarApps{screenName, onlyVisible: true}` (uncloaked
windows on this screen; one icon per window, or first per app if hideDuplicates). Rust: the `winvd` crate wraps
these COM interfaces; or ignore this fallback (komorebi is always running here). Ambiguous priority for the port —
recommend implementing komorebi only first.

## 6. Config / persisted settings
Read-only, from `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (ThemeSettings):
* `workspaceIcons` (true) → showAppIcons
* `hideEmptyWorkspaces` (true)
* `virtualDesktops` (true)
Nothing written.

## 7. Edge cases / gotchas
* With `hideEmptyWorkspaces`, scrolling still steps through hidden empty workspaces (count includes them); the target
  becomes visible only because it becomes active. The newly shown pill appears instantly, then animates.
* Clicking/scrolling sets the optimistic `switchingTo`; if the WM reports the switch on a different monitor or not
  at all, the pill snaps back after 1.5 s.
* Accumulator `scrolled` is never decayed: leftover touchpad deltas below 120 persist until the next scroll.
* All buttons are 32 px wide regardless of state, so the container width is constant (32) — only its height animates.
* Pill radius uses `min(w,h)/2` of the animated size, so it's always a capsule, even mid-overshoot.
* Active pill length only grows beyond 32 when icons need it: 1 icon = 32 exactly; 2 icons = 16+6+16+16 = 54;
  n icons = 22n + 10.
* Icon click handlers sit inside the pill; make sure the hit-test on an icon focuses the window and doesn't trigger a
  workspace switch (it would be a no-op anyway since the pill is active).
* `name` shown only by the (disabled) tooltip and accessibility; the bar shows no text.
* The pill body `scale` shrinks around its centre without changing layout size.
* Widget is hidden (0 size) when nothing is connected and `offlineLabel` is empty; then the 14 px slot gap also
  disappears (Qt positioners skip children that are invisible or have 0 width/height; the widget's Loader gets
  height `ceil(0) = 0`). The same applies to every widget in these specs.
