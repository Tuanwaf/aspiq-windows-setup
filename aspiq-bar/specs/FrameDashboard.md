# FrameDashboard: shell, open/close, panel shape, tabs, mini player, shared services

Source: `C:\Users\Aspiq\.config\yasb\widgets\FrameDashboard\FrameDashboard.qml` (1118 lines), plus the pages
`OverviewPage.qml`, `MediaPage.qml`, `PerformancePage.qml`, `WeatherPage.qml`, the helper `HistoryGraph.qml`, the
scripts `claude-usage.ps1` and `sensors.ps1`, and `avatar.jpg`.

Per-tab specs:
- `FrameDashboard-Overview.md` (tab 0 "Dashboard")
- `FrameDashboard-Media.md` (tab 1 "Media", including lyrics and the karaoke engine)
- `FrameDashboard-Performance.md` (tab 2 "Performance", including `HistoryGraph`)
- `FrameDashboard-Weather.md` (tab 3 "Weather")

All numbers are logical pixels (QML device-independent px; multiply by the monitor DPI scale).
Easing curves written `[x1, y1, x2, y2, 1, 1]` in QML (`Easing.BezierSpline`) are exactly CSS `cubic-bezier(x1, y1, x2, y2)`.
The spec names them:

| name | curve | used for |
|---|---|---|
| **spatial** | `cubic-bezier(0.38, 1.21, 0.22, 1)` (overshoots past 1 by about 4 to 5 %) | growing the panel, morphs, tab slide, indicator |
| **fadeIn** | `cubic-bezier(0.2, 0, 0, 1)` | content fade-in, gauge sweeps, lyric opacity |
| **exit** | `cubic-bezier(0.05, 0.7, 0.1, 1)` | closing (shrink and fade) |

---

## 1. Purpose, placement, what it embeds

A Caelestia-style dashboard that grows down out of the middle of the **top** frame border (`frame-top`, 10 px thick,
`config.yaml` → `bars.frame-top.widgets.center[0]`). It takes no visible room on the bar: the widget item is an
invisible **hover zone 400 px long × bar height (10 px)** (`hoverLength: 400`, `implicitHeight: bar.height`).
The other centre widgets on that bar (`FrameWallpaperSync`, `FrameWallpapers`, `FrameWelcome`) have no size,
so the zone sits centred on the top bar. This assumes YASB hides zero-size widgets so they add no spacing; the frame layout's `spacing: 14` applies only between visible items.

It has 4 tabs (`tabs` array): Dashboard (`dashboard`), Media (`music_note`), Performance (`speed`), Weather
(`partly_cloudy_day`). The tab shown is kept in `currentTab` (default 0). It survives close/open but **not** a restart (it isn't persisted).

It also owns a second, separate popup: the **mini player island** ("Frame Media", section 7). It is a `FrameDrawer` that hangs from the
same spot under the top bar while the dashboard is closed and the user has pinned media.

Embedded/borrowed pieces:
- Weather pictures come from `..\FrameWeather\icons\*.svg` (shared with the FrameWeather widget).
- `Holidays` singleton and `ThemeSettings` singleton from `..\FrameWelcome\` (Holidays.qml, ThemeSettings.qml).
- `HistoryGraph.qml` (from the amnweb.hwmonitor addon) for the CPU/GPU/network sparklines.
- `FrameDrawer.qml` (layouts) is only used for the mini island. The dashboard panel itself is a hand-rolled
  `PopupWindow` with the **same** outline math as FrameDrawer (copied, specialised for the top edge).

## 2. The panel window and its shape

### Window
- A separate top-level window (`PopupWindow`, flags `Tool | Frameless | StaysOnTop | NoDropShadow`, transparent).
  If it was opened by hover, it also gets `WindowDoesNotAcceptFocus`, which maps to `WS_EX_NOACTIVATE`, so the foreground app keeps focus.
  If it was opened pinned (hotkey or weather edit), it is activatable and focused. Title: `"Frame Dashboard"`.
- `place()` runs on every open, and again whenever `contents.implicitWidth/Height` changes while the panel is visible (for example when
  the forecast arrives):
  - `pageWidth = max(implicitWidth of all 4 pages)`, `pageHeight = max(implicitHeight of all 4 pages)`
  - `chrome = contents.implicitHeight - pages.Layout.preferredHeight` (tab bar + indicator + spacings, see §4)
  - `width = max(tabBar.implicitWidth, pageWidth) + 2*padding(16) + 2*fillet(18)`. tabBar.implicitWidth is effectively 0
    because the tab delegates have no implicitWidth.
  - `height = ceil((chrome + pageHeight + 2*16) * 1.15)`. The extra 15 % leaves room for the spatial overshoot, so the window
    never resizes while it morphs.
  - `x = round(bar.globalX + (bar.width - width)/2)`, `y = round(bar.globalY + bar.height)`. The window hangs from the bar's
    bottom edge, centred on the top bar, **not** on the hover zone. They are the same here.
- The whole window is the hit area. A press anywhere in the window that is **outside the panel body** closes the dashboard.

### Panel geometry (animated)
- `length` (along the bar) = `contents.implicitWidth + 2*16`, which is the current tab's width + 32.
- `targetDepth` (down from the bar) = `contents.implicitHeight + 2*16`.
- Both have a `Behavior`: while visible, any change animates over **450 ms spatial**. This is the "morph to the
  new tab's size" effect. When the panel opens, values are set before `show()`, so they don't animate then.
- `reveal` 0 to 1 is the open progress. `shownDepth = max(0, targetDepth * reveal)`.
- `start = (windowWidth - length)/2`, the panel's left x inside the window (centred).
- The panel **body** is an item at `x = start`, `width = length`, `height = shownDepth`, with **clip on**. The contents column
  is anchored to the **bottom** of the body with `bottomMargin 16` and `x = 16`. So as the body grows, the contents slide
  down out of the bar (they are revealed bottom-first) rather than being uncovered top-to-bottom.
- Contents opacity = `contentsShown` (0 to 1).

### Outline path (fill = `panelColor` = the bar's colour = `colors.background`, no stroke)
Port of `outline()`. Coordinates: `along` = x in window, `across` = y in window (0 = the bar's bottom edge).
```
d = shownDepth, s = start, l = length, f = fillet = 18, c = min(cornerRadius 24, l/2), reach = f + c
if d <= 0 or l <= 0: draw nothing
run       = d >= reach ? reach : sqrt(reach² - (reach - d)²)
meetAlong = run * f / reach
meetAcross= f + (d - c - f) * f / reach
first = s + c ; last = s + l - c
M (first - run, 0)
if d >= reach:  A f f 0 0 1 (s, f)   ;  L (s, d - c)
else:           A f f 0 0 1 (first - run + meetAlong, meetAcross)
A c c 0 0 0 (first, d) ;  L (last, d)
if d >= reach:  A c c 0 0 0 (s + l, d - c) ;  L (s + l, f)
else:           A c c 0 0 0 (last + run - meetAlong, meetAcross)
A f f 0 0 1 (last + run, 0) ; Z
```
(QML's `arc(radius, sweep, …)` emits SVG sweep flag `1 - sweep`, so fillets (sweep 0) are SVG sweep-flag 1 and the bottom
corners (sweep 1) are SVG sweep-flag 0.) The result: concave 18 px fillets flaring into the bar at both top ends, a flat
bottom with 24 px convex corners. While shallow (d < 42), it is a rounded "mound" where the two arcs meet tangentially.
Direct2D: build with `ID2D1PathGeometry` + `AddArc` (D2D1_ARC_SEGMENT, size f/c, sweep CW/CCW accordingly).

### Shadow
`MultiEffect { shadowEnabled, shadowColor #000000, shadowOpacity 0.5, shadowBlur 0.8, blurMax 24 }`, no offset
(MultiEffect's default offsets are 0). So the blur is ≈ 0.8 × 24 ≈ 19 px, centred under the shape at 50 % black. Native: render the
path to an alpha mask, apply a D2D Gaussian blur (std-dev ≈ 19/2 to 19/3; tune by eye), composite at 0.5 alpha under the fill.
Note that the shadow is also drawn on the top side, but the fillets meet the bar there, so it only shows as a darkening on the bar region
outside the window. The window starts at the bar's bottom edge, so in practice the upward shadow is clipped by the window.

## 3. Opening, closing, hover logic, hotkey

### State
- `pinned` (bool): opened by the hotkey, or forced by the weather "edit place" button.
- `pointerOnPanel`: the pointer is inside the window **and** within the panel at its *full target size* plus `hoverMargin = 16`:
  `x ∈ [start-16, start+length+16]` and `y <= targetDepth + 16` (window coordinates). There is no lower bound on y, so the whole
  top of the window counts. It is evaluated on every pointer move via a HoverHandler that covers the window. That handler is disabled once
  the panel is hidden or in its final 2 frames.
- `barHolds`: the pointer is on the **top bar** (`frame.pointerAlong`, the pointer's global x while it is over the bar, else NaN)
  within `[panelGlobalX + start - 16, panelGlobalX + start + length + 16]`. It only counts while the panel is visible, not closing,
  and `bar.lastOpened === dashboard`. `lastOpened` is a per-bar "last panel opened" token, shared with FrameNotes and FrameWallpapers on the same bar, so only the
  most recently opened panel is held by the bar.
- `zoneHover`: the pointer is over the 400 px hover zone.

### open(pin)
1. Stop the close timer. Set `bar.lastOpened = dashboard`.
2. If already visible and not closing: if `pin && !pinned`, set pinned, activate the window, and focus the key item, so a hover-opened dashboard
   becomes pinned by the hotkey. Return.
3. Otherwise: `pinned = pin`, stop the exit animation, `now = new Date()`, `power.refresh()` (uptime),
   run the window-manager check (see §8: its result is unused), re-check whether the sensors file exists, read the CPU name once if
   still empty, run the Claude usage script, `fetchLyrics()`, `place()`, show, raise, (if pin: activate + focus), and
   restart the **enter** animation.

### Enter animation (parallel)
- `reveal → 1`: **450 ms spatial** (from its current value, so re-opening mid-close continues smoothly).
- `contentsShown → 1`: **220 ms fadeIn**.

### close()
Ignored if hidden or already closing. Otherwise it stops enter and starts **exit** (parallel):
- `reveal → 0`: **247.5 ms** (450 × 0.55) exit curve.
- `contentsShown → 0`: **132 ms** (220 × 0.6) exit curve.
- When finished: `framesUntilHidden = 2`. After two more rendered frames, hide the window and reset `reveal = contentsShown = 0`.
  Native: just hide after the animation ends.
- Once closing, the pointer moving back onto the panel does **not** cancel it. Hovering the zone again calls `open(false)`.
  Because `exit.running`, that takes the full open path and grows it again from the current reveal.

### Close triggers
- **Hover-opened**: `closeTimer` (**80 ms**, `closeDelay`) restarts whenever the zone is left, the pointer leaves the panel area,
  or `barHolds` becomes false. When it fires it closes only if `!pinned && !zoneHover && !pointerOnPanel && !barHolds`.
- **Pinned**: Escape (key item focused), a press inside the window outside the body, or the window losing activation
  (`onActiveChanged`: inactive while visible and pinned → close, so clicking any other app closes it).
- The hotkey toggles: if visible and not closing → close, else `open(true)`.

### Hotkey
`ThemeSettings.dashboardHotkey`, default `""` (off). The user's settings.json has `"dashboardHotkey": ""`. The format is YASB
Hotkey syntax, for example `"alt+d"`. Settings path: `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json`.
Native: `RegisterHotKey` (or a low-level keyboard hook if Alt+Space-style combos conflict).

## 4. Chrome: tab bar, indicator, page container

`contents` = ColumnLayout, spacing **12**, x = 16, bottom-anchored (see §2).

### Tab bar (RowLayout, spacing 0, fills width)
4 delegates, each `Layout.fillWidth` with implicitWidth 0, so they are **equal quarters** of the contents width.
Each delegate: height = `tabColumn.implicitHeight + 10`. The tab column (spacing 2) is centred in the delegate:
- Icon: Material Symbols Rounded, **18 px**, the glyph name from the tab, colour `tint`.
- Label: Rubik **12 px**, weight **600 if current else 400**, colour `tint`.
- `tint` = current → `accent`; hovered → `text`; else → `textSecondary`. The colour snaps; there is no colour animation.
- Cursor: pointing hand. Click (TapHandler) → `currentTab = index`.
Approximate height: 18 px icon line (Material Symbols line height ≈ 18 to 24; measure) + 2 + ~15 (Rubik 12 line height) + 10 ≈ 45 to 50.

### Indicator (Item, fills width, `Layout.topMargin: -12`, height 3)
The topMargin cancels the column spacing, so it sits directly under the tab bar.
- Divider: 1 px line at the item's bottom across the full width, colour `divider` (text α0.14).
- Stroke: width = `tabWidth * 0.4` (tabWidth = width/4), height 3, radius 1.5, colour `accent`,
  `x = currentTab * tabWidth + (tabWidth - w)/2`. **x animates 450 ms spatial** (it overshoots slightly).

### Pages (StackLayout)
- Preferred size = the **current** page's implicit size. That drives `contents` and so the panel `length`/`targetDepth`
  morph (450 ms spatial).
- Only the current page is visible. The old page disappears instantly; there is no cross-fade.
- On `currentIndex` change: a `Translate.x` animates from **+40** (moving to a higher index) or **-40** (to a lower one) to **0**,
  **450 ms spatial**. At the same time, the pages' opacity animates **0 → 1, 220 ms fadeIn**. The tab bar does not move.
- The window doesn't resize between tabs (sized to the biggest page), only the drawn panel morphs.

Page widths and heights are in the tab specs. Roughly: Overview ≈ 940 × ~370 to 420, Media ≈ 916 × 300, Performance ≈ 820 × ~375,
Weather ≥ 820 wide, ~250 tall. The panel visibly changes width when switching tabs.

## 5. Shared formatting helpers (used by the pages)
- `gigabytes(bytes)` = `(bytes / 1073741824).toFixed(1)` (GiB, 1 decimal, no unit).
- `uptimeText(s)`: `d = floor(s/86400)`, `h = floor(s%86400/3600)`, `m = floor(s%3600/60)`.
  If d>0: `"%d d %h h"`; else if h>0: `"%h h %m min"`; else `"%m min"`.
- `timeText(sec)` = `m:ss` (minutes not padded, seconds 2-digit, floor, clamped ≥ 0).
- `speed(Bps)`: units `B/s, KB/s, MB/s, GB/s`, divide by **1024** while ≥ 1024. Format with `toFixed(1)` if `value < 10 && unit > 0`,
  else `toFixed(0)`. Joined with a space: `"3.4 MB/s"`, `"512 B/s"`, `"12 KB/s"`.
- `join(parts)` joins non-empty parts with `" · "` (defined but unused by current pages).
- `range(part)`: `"%min – %max °C"` from `extremes` (defined but **unused** by the current pages).
- `picture(condition)`: maps YASB's condition key to `..\FrameWeather\icons\<file>`:
  `sunnyDay→sunny-day.svg, clearNight→clear-night.svg, cloudyDay→cloudy-day.svg, cloudyNight→cloudy-night.svg,
  foggyDay/foggyNight→foggy.svg, drizzleDay/drizzleNight→drizzle.svg, rainyDay→rainy-day.svg, rainyNight→rainy-night.svg,
  snowyDay/snowyNight→snowy.svg, thunderstormDay/thunderstormNight→thunderstorm.svg`; unknown → `sunny-day.svg`.
- `use24Hour` = `ThemeSettings.use24Hour`: `clock` setting `"auto"` (the current value) → 24 h if the Windows locale's short
  time format contains `H` (native: `GetLocaleInfoEx(LOCALE_NAME_USER_DEFAULT, LOCALE_SSHORTTIME)` contains 'H'); `"24h"`/`"12h"` force it.

## 6. Timers and services owned by the dashboard (shared by pages)

| thing | when it runs | period | what |
|---|---|---|---|
| clock `now` | panel visible | 1000 ms | `now = new Date()` (also set on open) |
| monitors (CPU/Memory/GPU/Network YASB monitors) | `Loader.active: panel.visible` | YASB default interval | created on open, destroyed on close |
| history sampler | while monitors exist | 1000 ms | push cpu %, gpu %, mem %, down B/s, up B/s into 60-entry arrays (`historyLength 60`, oldest first). Arrays persist across closes (not cleared), so there are gaps while closed |
| sensors reader | `sensorsInstalled && panel.visible`, triggered on start | 2000 ms | parse `%ProgramFiles%\yasbelestia\sensors.json`; keep only if `now - reading.time < 10 s` else `{}`; track min/max temps in `extremes` |
| Claude usage process | `panel.visible` (+ `run()` on each open) | 300 000 ms, timeout 25 000 ms | see below |
| nvidia-smi | visible && tab 2 && no sensor GPU && GPU name matches /nvidia/i | 2000 ms | `nvidia-smi.exe --query-gpu=clocks.gr --format=csv,noheader,nounits` → `gpuClock` (**never displayed**) |
| lyrics playhead | visible && tab 1 && playing | 33 ms | `playhead = estimate()` (see Media spec) |
| NowPlaying position | always | 1000 ms while panel or mini visible, else 30 000 ms | YASB `positionInterval` |
| WindowList | `panel.visible || miniShown` | event | find the player's window icon |

### Claude usage (`claude-usage.ps1`, from the amnweb.claudeusage addon, unchanged)
Command: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File claude-usage.ps1 usage 300000 cached -CacheHome %LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameDashboard\claude-usage`, output parsed as JSON.
What the script does for `usage`:
1. Reads `$env:CLAUDE_CONFIG_DIR` or `~\.claude\.credentials.json` → `claudeAiOauth.accessToken`, `expiresAt` (ms).
   If there's no token → `{signedIn:false, error:"Sign in to Claude Code…"}`.
2. Reads the cache `<CacheHome>\limits.json` (`{limits, fetchedAt}`). If `expiresAt` ≤ now → returns the cached limits with
   `expired:true` and error "Claude Code's sign-in has expired…". If the cache is younger than the interval (300 000 ms) and the mode isn't
   `force` → it returns the cache.
3. Otherwise `GET https://api.anthropic.com/api/oauth/usage` with headers `Authorization: Bearer <token>`,
   `anthropic-beta: oauth-2025-04-20`, 15 s timeout, no redirects. On HTTP errors it returns the cache with an error text
   (401 → expired, 429 → rate limited, 0 → could not read, else "Anthropic returned HTTP n.").
4. Converts `five_hour` → `{key:"five_hour", name:"5-hour", percent: utilization, resetsAt: unix ms}`, `seven_day` →
   `{key:"seven_day", name:"7-day", …}`, plus every `limits[]` entry with `kind == "weekly_scoped"` and a
   `scope.model.display_name` → `{key:"model", name:<display_name>, …}`. `percent` = `utilization` (or `percent`).
   It writes the cache atomically (temp file + `File.Replace`).
5. Output: `{signedIn, expiresAt, limits[], fetchedAt, error, expired?}`.
The script also has `history` (token history from `~\.claude\projects\**\*.jsonl`) and `status`
(`https://status.claude.com/api/v2/status.json`) operations, but the dashboard **never calls them**.
The dashboard maps limits: `five_hour` → "5 hours", `seven_day` → "7 days", others keep `name`. The `error`/`expired` fields
are **ignored by the UI**.
**Native**: do the same in Rust (read the JSON credentials, HTTPS GET via WinHTTP/`ureq`/`reqwest`, cache file in your own app
data folder, 5-minute TTL, refresh on open and every 5 min while open). You can keep reading/writing the same `limits.json`
for continuity.

### Sensors (`sensors.ps1`), optional, not installed on this machine
`%ProgramFiles%\yasbelestia\sensors.json` does not exist here, so `sensors = {}` and every temperature falls back to YASB's
GPU temp (NVML/ADL) or 0. What the script does: `-Install` self-elevates. It requires the PawnIO driver
(`%ProgramFiles%\PawnIO\PawnIOLib.dll`), downloads LibreHardwareMonitor v0.9.6 zip (SHA256-pinned
`086D9F1B…C001`), extracts the root DLLs to `%ProgramFiles%\yasbelestia`, copies itself there, and registers the scheduled task
`yasbelestia sensors` (SYSTEM, at startup, unlimited, 3 restarts at 1 min). It removes the old task `yasbelestia CPU temperature`.
`-Uninstall` removes the task and folder. Run without switches (as the task), it loops forever: every **2 s** it writes
`{"time": unixSeconds, "cpu": {name,temp,clock,voltage,power}, "gpu": {name,temp,clock,voltage,power}}`. It picks the first
non-null, >0 sensor by preferred names: CPU temp `Core (Tctl/Tdie)`, `CPU Package`, `Core (Tdie)`, `Core (Tctl)`, `Package`, `Core Average`, else /Core|CPU/;
CPU clock `Cores (Average)`, `Core #1`, else /Core/; GPU temp `GPU Core`, `GPU Hot Spot`, else /GPU/. The GPU is NVIDIA before AMD before Intel.
Errors go to `sensors.log`. Fields used by the UI: `cpu.name`, `cpu.temp`, `cpu.clock` (MHz), `gpu.name`, `gpu.temp`.
**Native**: CPU temperature on Windows needs a kernel driver (no user-mode API is reliable). Option A: keep reading the same
`sensors.json` if the user installs the task. Option B: `MSAcpi_ThermalZoneTemperature` via WMI (inaccurate, often absent).
Option C: skip it; the UI falls back cleanly when temp ≤ 0.

## 7. Mini player island ("Frame Media")

A `FrameDrawer` on the top bar, `align center`, `padding 6`, `fillet 12`, `cornerRadius 18`, `keepOpen: true`,
title `"Frame Media"`. It uses the FrameDrawer outline/shadow/animations (same as §2/§3 but with these radii: fillets 12, corners 18).
Its enter/exit timings are FrameDrawer's defaults: 450 ms spatial reveal, 220 ms fadeIn contents; exit 247.5 ms / 132 ms.

- **Shown when** `miniShown = ThemeSettings.mediaPinned && primary && player.available && !panel.visible && barWindowVisible`.
  `primary` = this bar's screen is `Qt.application.screens[0]`. Changes call `mini.open(false)` / `mini.close()`.
  A one-shot **1500 ms** timer at startup opens it if already pinned. Opening the dashboard hides the island (`!panel.visible`)
  and closing the dashboard brings it back. Both grow from the same spot.
- `keepOpen: true` means the hover/close timer never closes it. It isn't pinned, so it never takes focus.
  FrameDrawer's "press inside the window outside the body closes it" still applies. That closes it until `miniShown` next
  changes (an edge case; probably not worth reproducing).
- Contents: RowLayout spacing **10**:
  1. Cover 24×24. A placeholder rect radius **12** (`cornerRadius - padding` = 18 - 6) in `card` colour while the image isn't ready.
     The image (decoded at 48×48, PreserveAspectCrop) is masked to the same rounded rect, radius 12.
  2. Label fixed width **260**, centred, elide right, Rubik **12 px weight 600**, colour `text`. Rich text:
     `title` + (if artist non-empty) `" · " + artist` in `textSecondary`.
  3. "cava" bars: 6 bands (`AudioLevels`, running while the island is visible && playing), Row spacing 2,
     each bar width **2**, height `2 + level*14` (2 to 16 px), radius 1, colour `accent`, vertically centred (it grows both ways
     from the middle). Right margin 4.
- Size: content ≈ 24+10+260+10+(6·2+5·2)+4 = **330** × max(24, ~16) = 24. Panel length 342, depth 36. The window is 366 wide
  (length + 2·fillet) × ceil(36·1.15) = 42.
- Click anywhere on it (TapHandler on the drawer) → `player.playPause()`.
- The pin toggle lives on the Media tab (`togglePin()` → `ThemeSettings.set("mediaPinned", !mediaPinned)`, persisted to settings.json).

## 8. Data sources: summary and native suggestions

| data | YASB source | native Rust suggestion |
|---|---|---|
| Media (title, artist, album, art, position, duration, playing, capabilities, shuffle, repeat, appName, process) | `NowPlaying` (Python `core/services/media/now_playing.py`, the GSMTC "current session" WinRT API; album art served by an image provider keyed by revision) | `windows` crate `Windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager::RequestAsync()` → `GetCurrentSession()`; `TryGetMediaPropertiesAsync` (Title, Artist, AlbumTitle, Thumbnail → `OpenReadAsync` → WIC decode); `GetTimelineProperties` (Position, EndTime, LastUpdatedTime; extrapolate position yourself); `GetPlaybackInfo` (Controls.IsPlayPauseToggleEnabled/IsPreviousEnabled/IsNextEnabled/IsPlaybackPositionEnabled/IsShuffleEnabled/IsRepeatEnabled, IsShuffleActive, AutoRepeatMode None/Track/List → "none"/"track"/"list"). Listen to `CurrentSessionChanged`, `MediaPropertiesChanged`, `PlaybackInfoChanged`, `TimelinePropertiesChanged`. Commands: `TryTogglePlayPauseAsync`, `TrySkipPreviousAsync`, `TrySkipNextAsync`, `TryChangePlaybackPositionAsync(ticks = seconds*1e7)`, `TryChangeShuffleActiveAsync`, `TryChangeAutoRepeatModeAsync` (cycle none→list→track→none; YASB's exact cycle order is unknown). appName: `SourceAppUserModelId` → shell `shell:AppsFolder\<AUMID>` display name (`SHCreateItemFromParsingName` + `GetDisplayName`), or the exe's FileDescription for desktop apps. process: map the AUMID to a running process (desktop apps often report the exe name, e.g. `Spotify.exe`). |
| Audio bands (64 on the Media tab, 6 in the island) | `AudioLevels` (WASAPI loopback of the default output, real FFT with a Hann window, log-spaced bands, attack/decay smoothing framerate-independent, auto-sensitivity gain; levels 0..1, index 0 = lowest frequency) | WASAPI `IAudioClient` with `AUDCLNT_STREAMFLAGS_LOOPBACK` on the default render endpoint; FFT (`realfft`/`rustfft`) of a 1024/2048 window; log-spaced bands ~40 Hz to 16 kHz; per-frame `level = max(new, old*decay)`-style smoothing; auto-gain. Run only while visible. |
| Window icon of the player | `WindowList.windows[].process/icon` | `EnumWindows` + `GetWindowThreadProcessId` + `QueryFullProcessImageNameW`; icon via `WM_GETICON`/`GCLP_HICON` or `SHGetFileInfoW`/`IShellItemImageFactory` on the exe |
| CPU % / freq / cores | `CpuMonitor` (PDH `\Processor Information(_Total)\% Processor Utility`, falling back to `% Processor Time`; frequency from `% Processor Performance` × base MHz; cores via `GetSystemInfo`/`GetLogicalProcessorInformationEx`). Fields: `percent.total`, `freq.current` (MHz), `cores.physical`, `cores.total` | the same PDH counters (`PdhAddEnglishCounterW`), 1 s collection. Base MHz from `CallNtPowerInformation(ProcessorInformation)` MaxMhz or registry `~MHz` |
| CPU name | `Get-CimInstance Win32_Processor` (PowerShell, once) | registry `HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0\ProcessorNameString` (trim) |
| Memory | `MemoryMonitor` (`GlobalMemoryStatusEx`): `virtual.percent`, `virtual.used`, `virtual.total` (bytes) | `GlobalMemoryStatusEx`: total = ullTotalPhys, used = total - ullAvailPhys, percent = dwMemoryLoad or used/total |
| GPU | `GpuMonitor` (DXGI adapter enumeration skipping WARP; PDH `\GPU Engine(*)\Utilization Percentage`, `\GPU Adapter Memory(*)\Dedicated Usage`; NVML temp/fan/power for NVIDIA, ADL for AMD). Fields used: `utilization`, `name`, `temp`, `mem_used`, `mem_total` (bytes) | DXGI `IDXGIFactory1::EnumAdapters1` (name, DedicatedVideoMemory, LUID); PDH GPU Engine counters filtered by `luid_0x…` (Task Manager-style: sum per engine type, take the max over types, usually `engtype_3D`); VRAM used from `GPU Adapter Memory(*)\Dedicated Usage`; temp via `nvml.dll` `nvmlDeviceGetTemperature` (load dynamically) or `D3DKMTQueryAdapterInfo(KMTQAITYPE_ADAPTERPERFDATA)` Temperature (deci-°C... verify units) |
| Network | `NetworkTrafficMonitor` (interface "auto" = the internet adapter): `downloadRate`, `uploadRate` (B/s), `sessionDownloaded`, `sessionUploaded` (bytes since the sampler started; exact session semantics are ambiguous) | `GetBestInterfaceEx` → `GetIfEntry2` every 1 s; delta of `InOctets`/`OutOctets`; session totals = cumulative deltas since app start |
| System drive | PowerShell `Get-PSDrive` once a minute while the Performance tab is visible | `GetDiskFreeSpaceExW(%SystemDrive%\)` → used = total - totalFree |
| Uptime | `PowerSession.uptime` (`GetTickCount64`), refreshed on open | `GetTickCount64() / 1000` |
| User name | `PowerSession.userName` **doesn't exist** in YASB → falls back to `%USERNAME%` | `GetUserNameW` / env `USERNAME` (the QML shows the logon name, not the display name) |
| Avatar | `PowerSession.avatar` **doesn't exist** → `widgets\FrameDashboard\avatar.jpg` (101 KB) | ship/copy `avatar.jpg`; optionally the Windows account picture `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\<SID>\Image192` |
| Weather | `WeatherForecast` (Open-Meteo `https://api.open-meteo.com/v1/forecast`, geocoding `https://geocoding-api.open-meteo.com/v1/search`; place and cached forecast in `%LOCALAPPDATA%\YASB\services\weather\locations.json` under id `"weather"`; WMO code → condition key + text) | see the Weather spec |
| Holidays | `Holidays` singleton → `https://date.nager.at/api/v3/PublicHolidays/{year}/{CC}`, cached in `…\FrameWelcome\holidays.json` | see the Overview spec |
| Lyrics | `XMLHttpRequest` to `https://lrclib.net/api/search` | see the Media spec |
| Window manager | PowerShell `Get-Process komorebi, glazewm, leopardwm` on every open → `windowManager` | **unused by any page**. Skip it. |

## 9. Persisted settings read/written
- `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (ThemeSettings; pretty JSON, 2-space indent;
  the whole object is rewritten on each `set`). Read: `units` ("metric"), `clock` ("auto"), `mediaPinned` (false),
  `dashboardHotkey` (""). Written: `mediaPinned` (pin pill).
- `…\FrameDashboard\claude-usage\limits.json` (script cache).
- `…\FrameWelcome\holidays.json` (`{"MY-2026": [{date, name}], …}`, keyed `CC-year`).
- `%LOCALAPPDATA%\YASB\services\weather\locations.json` (YASB's weather place + cached forecast; written by `setLocation`).
- `%ProgramFiles%\yasbelestia\sensors.json` (read only, optional).

## 10. Theme tokens (themes/matugen.qml)
All colours come from one seed (currently `#93b7dd`, regenerated by matugen when the wallpaper changes). With `H`, `S` = the seed's HSL hue and saturation, `L` = its lightness:
- `accent` = `text` = `hsla(H, S*0.55, 0.90, 1)`. Currently ≈ `#dee5ed`.
- `textSecondary` = text α0.78; `textTertiary` = text α0.58; `textDisabled` = text α0.38.
- `background` = `textOnAccent` = `hsla(H, S, min(L, S<0.08 ? 0.21 : 0.26), 1)`. Currently ≈ `#204165`. This is also the bar colour
  and the dashboard `panelColor`.
- `card` = `Qt.darker(background, 1.45)` (HSV value ÷ 1.45). Currently ≈ `#162d46`.
- `control` = darker ×1.25 (≈ `#1a3451`); `controlHover` ×1.12; `controlPressed` ×1.6; `backgroundSecondary` ×1.18.
- `hover` = text α0.10 (dashboard **`trackColor`**); `pressed` = text α0.14; `selected` α0.12; `divider` α0.14;
  `border` α0.16; `cardBorder`/`controlBorder` α0.12.
- `critical` `#ffb4ab`, `warning` `#eccf79`, `success` `#78e278`.
- Fonts: text **Rubik** (variable font `Rubik-VariableFont_wght.ttf`, user-installed in `%LOCALAPPDATA%\Microsoft\Windows\Fonts`),
  icons **Material Symbols Rounded** (variable font `MaterialSymbolsRounded.ttf`, weight 400, FILL 0) rendered **by ligature
  name** (`text: "dashboard"`). DirectWrite applies `liga` by default, so passing the ligature string works and avoids a codepoint table.
- Dashboard aliases: `cardColor = card`, `textColor = text`, `secondaryColor = textSecondary`,
  `tertiaryColor = textTertiary`, `accentColor = accent`, `textOnAccentColor = textOnAccent`, `trackColor = hover`.
  The base font is Rubik **12 px** (`font.pixelSize: 12`).
- Dashboard constants: `fillet 18`, `cornerRadius 24`, `padding 16`, `spacing 10`, `cardRadius 18`, `sideColumn 200`,
  `middleColumn 300`, `spatialDuration 450`, `fadeDuration 220`, `hoverMargin 16`, `closeDelay 80`.

### Material Symbols codepoints (fallback if not using ligatures; verify against the installed font)
dashboard U+E871 · music_note U+E405 · speed U+E9E4 · partly_cloudy_day U+F172 · schedule U+E8B5 · auto_awesome U+E65F ·
memory U+E322 · memory_alt U+F7A3 · developer_board U+E30D · skip_previous U+E045 · skip_next U+E044 · play_arrow U+E037 ·
pause U+E034 · shuffle U+E043 · repeat U+E040 · repeat_one U+E041 · push_pin U+F10D · device_thermostat U+E1FF · info U+E88E ·
hard_drive U+F80E · swap_vert U+E8D5 · download U+F090 · upload U+F09B · sync_alt U+EA18 · location_on U+E0C8 · edit U+E3C9 ·
humidity_percentage U+F87E · air U+EFD8 · umbrella U+F1AD.

## 11. Edge cases and gotchas
- **The panel shape and the content reveal are coupled**: contents are bottom-anchored in a clipped body whose height is
  `targetDepth*reveal`. The spatial curve overshoots (reveal > 1), so the body briefly gets deeper than the content and the
  window must have 15 % slack. Reproduce this or the "bounce" looks wrong.
- Hover hit-testing uses the **target** size (not the animated size) + 16 px margin, so a fast downward move from the bar lands
  "on" the panel while it is still tiny.
- The bar keeps the panel open anywhere along the panel's span (± 16 px), not just over the 400 px zone. That needs the
  pointer position on the bar window (`frame.pointerAlong`). In a single-process Rust app this is just a shared pointer state.
- Hover-opened panels must not steal focus (WS_EX_NOACTIVATE + `SWP_NOACTIVATE` on show). Pinned ones must activate (for Escape and the weather TextField) and close on deactivation (`WM_ACTIVATE` WA_INACTIVE).
- Tab changes resize the panel with a 450 ms morph, and the content of the new tab is laid out at its final size immediately. Only
  the clip/outline animates, plus the 40 px slide and fade.
- `history` arrays keep sampling only while open. After reopening, the graph shows old samples followed by new ones with no gap marker.
- Dead code you can drop: `windowManager`, `gpuClock`/nvidia-smi, `extremes`/`range()`, `join()`, sensor voltage/power.
- The cover retry: YASB can serve a failed cover right after start, so on `Image.Error` it retries up to **5 times, 1 s apart**
  by blanking and resetting the source. `coverTries` resets on a thumbnail change. Native: just re-request the GSMTC thumbnail on
  failure (bounded retries).
- The README screenshot `.github\screenshots\dashboard.png` predates the customisations (it shows vertical bars for
  CPU/RAM/GPU, not rings). The QML is authoritative.
