# FrameWelcome - welcome guide, theme settings, what's new

Sources: `widgets/FrameWelcome/FrameWelcome.qml` (2206 lines), `Welcome.qml`, `ThemeSettings.qml`, `Holidays.qml`,
`qmldir`, `install-fonts.ps1`, `setup-check.ps1`, `taskbar.ps1`, `images/*.png`, `manifest.json`, `changelog.json`,
`config.yaml`, `layouts/FrameMenu.qml`.

## 1. Purpose / placement
An 880 x 600 window centred on the primary screen with five guide pages (Welcome, What it needs, Settings, Where
things are, Extras) or a "What's new" page. It is also **the theme's settings UI** (the Settings page) and the owner of
first-start font installation. Lives in frame-top's center slot as a 0x0 item; only acts on the primary screen.
Opened automatically on first start / after a version bump, and from the bar menu (Welcome Guide / Theme Settings /
What's New).

Singletons (`qmldir`): `Welcome` (signal `openRequested(page)`, `installingFonts`, `fontsInstalled`, FontLoaders),
`ThemeSettings` (all persisted settings), `Holidays` (public holidays for calendars).

## 2. Visual layout

### 2.1 Tokens used
`panelColor = bar.color` (background), `cardColor = colors.card`, `fieldColor = colors.text a0.07`,
`textColor = text`, `secondaryColor = textSecondary`, `tertiaryColor = textTertiary`, `accentColor = accent`,
`textOnAccentColor = textOnAccent`, `hoverColor = hover`, `goodColor = success`, `warnColor = warning`,
`badColor = critical`. Text font = `theme.popup.font.family` (Rubik); icons = `theme.popup.iconFont.family`
(Material Symbols Rounded).

### 2.2 Reusable components
| component | spec |
|---|---|
| Label | Rubik 13 px, `text`, plain text, word wrap |
| Glyph | icon font 20 px, `textSecondary` |
| Pill (button) | height 36 (variants 30/28), width = content + 28, radius h/2; row spacing 6: optional glyph 16 px + label 13 px weight 600 no-wrap; filled -> bg `accent`, glyph/label `textOnAccent`; else bg `hover` when hovered else `restColor` (default `card`, `fieldColor` on cards), glyph/label `text`. Disabled -> opacity 0.5. Pressed -> scale 0.95 (120 ms). Colour change animated 160 ms. Hand cursor. |
| Heading | column spacing 4: title 24 px weight 700; subtitle 13 px `textSecondary` (hidden if empty) |
| Setting (card) | rect radius 14, `card`, inner margins 14, column spacing 10. Row (spacing 12): title 13/600 + description 11 px `textSecondary` (spacing 2); for boolean settings a switch at the right. Below: options as a Flow (spacing 6) of Pills h30 on `fieldColor` (filled = selected); below that, extra content (column spacing 6). Height = content + 28. |
| Switch | 42 x 24 r12; on -> `accent`; off -> `text a0.14` (`a0.20` hovered); colour 160 ms. Knob 18 x 18 r9, x = 3 (off) / 21 (on), 180 ms OutCubic; knob colour `textOnAccent` on / `text` off. Click toggles. |
| Page | opacity 1 when current else 0 (260 ms OutCubic), translate x 0 / -28 (pages before current) / +28 (after) (340 ms OutCubic); invisible at opacity 0; disabled when not current. |
| Reveal | per row when its page becomes active: opacity := 0, pause `80 + order*60` ms, fade to 1 in 300 ms OutCubic. |
| FloatingGlyph | icon 96 px `accent`, bobs translateY -6 -> 6 -> -6, 1600 ms each way InOutSine, infinite while its page shows. |

### 2.3 Window
- PopupWindow `Tool | Frameless | StaysOnTop | NoDropShadow`, transparent, focusable, title "yasbelestia",
  880 x 600, `x = screen0.virtualX + (screen0.width - 880)/2`, `y = screen0.virtualY + (screen0.height - 600)/2`
  (full screen bounds, not work area; recomputed on each open).
- Card: rect radius **28**, `panelColor`, 1 px border `colors.border`, has keyboard focus. No shadow.
- Open animation (`fadeIn`, parallel): opacity 0 -> 1, 300 ms OutCubic; scale 0.96 -> 1, 380 ms OutBack
  (Qt default overshoot 1.70158). Close: instant hide.
- Close glyph `close` (U+E14C) 20 px at top-right, 18 px margins, `textSecondary` (hover `text`), z above content.
- Layout: RowLayout with 12 px margins, spacing 0:
  - **Picture panel**: 340 wide x full height (576), radius 20, `card`, clipped; holds one Page per page index (0..5).
  - **Pages column**: margins 24 (left 32), spacing 16 -> about 460 wide: step label, pages area (fills), footer.
- Step label (guide mode only): "Step %1 of 5 · %name" (`·` U+00B7), 12 px 600 `accent`.
- Footer row (spacing 8): page dots (guide mode): 8 x 8 r4 each, spacing 6; current 22 wide `accent`; earlier
  `accent a0.45`; later `textTertiary`; width 260 ms OutCubic, colour 200 ms; click jumps to that page. Spacer.
  "Back" Pill (guide, page > 0). Primary Pill filled: last page or changes mode -> glyph `check` U+E5CA "Done" (close)
  else glyph `arrow_forward` U+E5C8 "Next".

### 2.4 Picture panel per page
- **0 Welcome**: MiniScreen (width 340 - 48 = 292, centred) cycling `zone` every **1700 ms** through
  `top, rightBottom, bottom, topRight, right` while visible and active.
- **1 What it needs**: ring 180 x 180, radius 80, stroke 12 round caps; track `text a0.08`; progress arc from -90 deg
  sweeping `360 * max(0.001, ready/total)` deg, colour `success` when complete else `accent`; progress animates
  700 ms OutCubic. Centre: "ready/total" 36 px 700; under it "Checking…" (while running) / "All set" / "Ready"
  `textSecondary`.
- **2 Settings**: sidebar, margins 16, spacing 4: "Settings" 20 px 700 (left margin 8, bottom 8); 7 section rows
  (56 high, radius 14, padding 12, spacing 12; selected `accent a0.18`, hovered `hover`, else transparent, colour
  160 ms; glyph 20 px `accent` if selected else `textSecondary`; name 13/600 + detail 11 `textSecondary`, both
  no-wrap elided); spacer; footer "Saved as you change them, and kept across updates of the theme." 11 px.
  Sections (glyph, name, detail):
  `partly_cloudy_day` U+F172 "Weather & time" "Place, units, clock"; `grid_view` U+E9B0 "Workspaces" "Pills, app bar";
  `wallpaper` U+E1BC "Wallpapers" "Where they come from"; `palette` U+E3B7 "Colours" "Scheme, dark or light";
  `dashboard` U+E871 "Panels" "Launcher, pop-ups, recorder"; `computer` U+E30A "System" "Screens, updates, taskbar";
  `keyboard` U+E312 "Shortcuts" "Launcher, wallpapers, session".
- **3 Where things are**: margins 24, spacing 16: MiniScreen (full width 292) for `keys[keyIndex]` (with the hotkey
  as a keycap for hotkey rows), below it `images/<image>.png` (PreserveAspectFit, smooth, mipmap) fading in 400 ms
  OutCubic on each change; fallback glyph 64 px `accent` (`menu` U+E5D2 for the left zone, else
  `power_settings_new` U+E8AC) when no image. Images available: dashboard, launcher, menu, notes, osd, session,
  utilities, wallpapers.
- **4 Extras**: FloatingGlyph `thermostat` U+F076.
- **5 What's new**: FloatingGlyph `new_releases` U+E031; "Version N" 13 px 600 `textSecondary`, 40 px from bottom.

### 2.5 MiniScreen (animated diagram of the frame)
- `implicitHeight = width*10/16`, radius 14, `panelColor`, border 1 px `text a0.08`. `edge = 6`, `side = 18`.
- Wallpaper area: x 18, y 6, w = width - 24, h = height - 12, radius 10, vertical gradient `accent a0.35` -> `a0.08`.
- Title "yasbelestia" centred in the wallpaper area, size `width*0.085` px, weight 700, z 1 (over panels).
- Left bar hints: 4 rects at x = 6, y from 12, spacing 4: 6 wide, height 6 (index 1: 14), r3; index 1 `accent`,
  others `textTertiary`. Clock hint: 8 x 12 r3 at x 5, y = height - 22, `textTertiary`.
- Panel per zone ([x, y, w, h] as fractions of the MiniScreen, growth direction):
  `top [0.28,0,0.44,0.42] down`; `topRight [0.7,0,0.27,0.52] down`; `right [0.86,0.3,0.14,0.4] left`;
  `rightBottom [0.68,0.4,0.32,0.6] left`; `bottom [0.3,0.52,0.4,0.48] up`; `center [0.32,0.3,0.36,0.4] fade`;
  `left [0,0.4,0.28,0.26] right`. Unknown zone -> top.
  `grow` 0 -> 1, **560 ms OutBack overshoot 1.1**, restarted on zone/hotkey change and creation. `p = max(0, grow)`.
  Down: height = fullH*p; up: y = fullY + fullH*(1 - min(1,p)), height = fullH*p; left: x = fullX + fullW*(1-min(1,p)),
  width = fullW*p; right: width = fullW*p; fade: opacity = min(1,p). Radius 10, `panelColor`, clipped.
  Inside: column at x = 10 (+14 when growing right), y = 10 (+6 when growing down), width = fullW - 20 (-18 right,
  -6 left), spacing 5, opacity min(1,p): 3 bars of width 100 %/75 %/50 %, height max(4, fullH*0.14), radius h/2;
  first `accent a0.7`, others `card`.
- Pointer (no hotkey): 12 x 12 circle `text`, 2 px border `accent`, centred on the zone's pointer point
  (`top [0.5,0.02]`, `topRight [0.9,0.02]`, `right [0.985,0.5]`, `rightBottom [0.985,0.88]`, `bottom [0.5,0.98]`,
  `center [0.5,0.5]`, `left [0.03,0.55]`), moves 420 ms OutCubic.
- Hotkey keycap (instead of pointer): h 28, w = label + 20, r8, fill `text`; label 12 px 700 in `panelColor`;
  horizontally centred + 9 px; y centre at 0.3*height for the bottom zone else 0.7*height; `scale = clamp(grow,0,1)`.

### 2.6 Text pages (right column)
- **0 Welcome**: vertically centred column (spacing 16): `waving_hand` U+E766 48 px `accent`, rotating about its
  bottom-right: 0 -> 14 -> -8 -> 14 -> 0 deg, 180 ms each InOutSine, then pause 2200 ms, looping while shown;
  Heading "Welcome to yasbelestia" / "A frame around your screen, with panels that grow out of it and colours taken
  from your wallpaper. This short guide checks what the theme needs, sets it up and shows where everything is.";
  "Version N · ← and → move between the pages" 12 px `textTertiary`.
- **1 What it needs**: Heading "What it needs" / "Checking…" or "Install what's missing, then check again.";
  requirement rows (spacing 12, Reveal order = index): glyph `check_circle` U+E86C `success` or `error` U+E000
  `critical`; name 13/600 + detail 11; if missing a Pill h30 glyph `content_copy` U+E14D with the fix command,
  click copies it to the clipboard. Requirements: window manager (komorebi if installed or if neither GlazeWM nor
  LeopardWM is: "Tiling and the workspaces; GlazeWM or LeopardWM work too", fix `winget install LGUG2Z.komorebi`;
  else GlazeWM / LeopardWM always ok); whkd only when komorebi is present ("komorebi's keys",
  `winget install LGUG2Z.whkd`); matugen ("Colours from the wallpaper", `cargo install matugen`).
  Fonts row (top margin 8, not counted in the ring): "Fonts in Windows" / "Rubik and Material Symbols, downloaded
  from Google and installed on the first start for your user, without administrator rights."; Pill h30: "Installed"
  (glyph check, disabled) / "Installing…" / "Install" (glyph `download` U+E171) -> run install-fonts.
  Bottom: Pill `refresh` U+E5D5 "Check again" (disabled while running).
- **2 Settings**: Flickable (no overscroll), column spacing 8: Heading = section name (bottom margin 8), then the
  section's Setting cards (see 4.2).
- **3 Where things are**: Heading "Where things are" / "Most panels open by resting the pointer on an edge of the
  frame. Point at a row to see it."; 8 rows (radius 12, margins 5, spacing 12; `accent a0.14` when it is the shown row,
  colour 200 ms; Reveal by index): keycap 140 x 26 r8 (`accent` + `textOnAccent` when shown, else `card` + `text`)
  label 12/600; action text 12 px (`text` when shown else `textSecondary`). Hovering a row selects it. The shown
  row advances every **2600 ms** unless the pointer is anywhere on this page. Rows (key, action, zone, image):
  | key | action | zone | image |
  |---|---|---|---|
  | Top edge, middle | Dashboard: overview, media, performance, weather | top | dashboard |
  | Top edge, right end | Notes and tasks | topRight | notes |
  | Right edge, middle | Volume and brightness | right | osd |
  | Right edge, bottom | Utilities: toggles, updates, power mode, Pomodoro | rightBottom | utilities |
  | keyText(launcherHotkey) e.g. Alt+Space | Launcher, also a click on the bottom edge's middle | bottom (keycap) | launcher |
  | keyText(wallpapersHotkey) Alt+Shift+U | Wallpapers, on the screen under the pointer | top (keycap) | wallpapers |
  | keyText(sessionHotkey) Alt+W | Session menu | right (keycap) | session |
  | Right-click a bar | Bar menu, with this guide | left | menu |
- **4 Extras**: Heading "Extras" / "Each is optional and can be set up later."; row: `thermostat` glyph `accent`,
  "Temperatures, clocks and voltages on the dashboard", detail = "Needs PawnIO: winget install namazso.PawnIO" if no
  PawnIO else "Of the CPU and the GPU, Intel, AMD or NVIDIA. Runs a small task as administrator from startup with
  LibreHardwareMonitor's library, which only writes a file for the dashboard."; Pill (enabled only with PawnIO and
  sensors not installed): "Installed" / "Update" (old cpu-temp task present) / "Install" -> runs
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File ../FrameDashboard/sensors.ps1 -Install` (elevates itself),
  then re-check. Row: `tune` U+E429 "Options" / "The settings page opens again from the bar menu. Every other option is a
  property at the top of a widget's file in the widgets folder, such as the launcher's hotkey."
- **5 What's new**: Heading "What's new" / "Since version N" (if changesSince > 0); ListView spacing 16 of
  `changelog.json` entries with `version > changesSince`: header "Version V · YYYY-MM-DD" `accent` 700; bullets
  "•" `accent` + change text 13 px, spacing 8 (top-aligned bullet).

## 3. Open / close logic and timing
```
start-up (primary only):
  Component.onCompleted: if Qt font families lack "Rubik" or "Material Symbols Rounded":
        Welcome.installingFonts = true  (all bars hide their slots; fonts notice window shows)
        run install-fonts.ps1
  Timer 2500 ms, single shot, runs when primary && !installingFonts && !fontsInstalled:
        if ThemeSettings.seenVersion < manifest.version: run install-fonts.ps1 (refresh after an update)
        else start()
  install-fonts finished: if result > 0 -> Welcome.fontsInstalled = true (FontLoaders load the files directly,
        since the running process doesn't see new fonts); installingFonts = false;
        guide visible ? re-run setup-check : start()
  install-fonts failed: installingFonts = false; if guide hidden -> start()
start():
  if ThemeSettings.resume != "": changesSince = (resume == "changes") ? seenVersion : 0; open(resume); set resume ""
  elif seenVersion == 0: open("guide")
  elif seenVersion < version: changesSince = seenVersion; open("changes")
bar menu: Welcome.openRequested(page) -> changesSince = 0; open(page)   // "guide" | "settings" | "changes"
open(newMode): mode = newMode=="changes" ? "changes" : "guide"; page = max(0, pages.indexOf(newMode))
               ("settings" -> page 2); configText = read config.yaml (CRLF -> LF); run setup-check; run taskbar.ps1
               (read only); centre; show; raise; requestActivate; fadeIn
close() (Done, Escape, close glyph): ThemeSettings.set("seenVersion", version); set("resume", ""); hide
YASB reload while visible (destruction): ThemeSettings.set("resume", mode=="changes" ? "changes" : pages[page])
```
- `manifest.json` version = **3**; `changelog.json` holds versions 3, 2, 1. Current `seenVersion` = 3 -> nothing
  opens automatically on this PC.
- Fonts notice window (while installing): 420 x 96 centred on screen 0, `Tool|Frameless|StaysOnTop|NoDropShadow`,
  rect r24 `panelColor`, 1 px `border`; "Setting up yasbelestia" 16 px 600 `text` and "Installing its fonts…" 12 px
  `textSecondary`, spacing 4, system default font (theme fonts not available yet).
- The guide does not close on deactivation or outside clicks; it is a normal (non-modal) topmost window.

## 4. Interactions

### 4.1 Keyboard / mouse (window level)
| input | effect |
|---|---|
| Esc | close() |
| → / ← | next / previous page (guide mode only; when the card has focus - not inside text fields) |
| close glyph, Done | close() |
| Next / Back / page dot | page change |
| row hover on page 3 | select that row (also pauses the auto-advance) |

### 4.2 Settings sections (each change saved immediately via `ThemeSettings.set`)
- **Weather & time**: "Place" card - text field (radius h/2, `fieldColor`, padding 14/8, 13 px, placeholder "Search a
  place, such as New York") showing "<name>, <region>" of the saved place; typing calls YASB's
  `WeatherForecast{locationId:"weather"}.search(text)` (debounced by the service); with >= 2 chars a result list
  (max 96 px high, rows 32 px r8, hover `hover`, "name · region") appears; clicking one calls `setLocation(result)`.
  Losing focus restores the saved text. The place is stored by YASB in
  `%LOCALAPPDATA%\YASB\services\weather\locations.json` under key `weather` (`name, latitude, longitude, country,
  admin1..3, timezone, cached_data`); forecasts from `https://api.open-meteo.com/v1/forecast` (search is presumably
  Open-Meteo geocoding - ambiguous). "Units": metric "Metric · °C, km/h" / imperial "Imperial · °F, mph".
  "Clock": auto "As Windows" / "24h" / "12h".
- **Workspaces**: switches `workspaceIcons` ("Window icons"), `hideEmptyWorkspaces`, `virtualDesktops`, `taskbar`
  ("App bar") with the descriptions in the QML.
- **Wallpapers**: "Source": auto "Automatic" / folders "Pictures" / wallpaperengine "Wallpaper Engine" (only if WE is
  installed). "Folder" card (hidden when source = wallpaperengine): path text (or "Your Pictures folder") 11 px elided
  middle, Pill "Choose…" opens a folder dialog (saved with backslashes), Pill "Reset" (when set) -> "".
- **Colours**: "Scheme" pills (Smart, Tonal, Vibrant, Expressive, Fidelity, Mono; disabled while applying or when
  matugen is missing; description "Needs matugen: cargo install matugen" then); "Mode" pills Dark (`dark_mode`
  U+E51C) / Light (`light_mode` U+E518). Picking: set `scheme`/`schemeMode`, run
  `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <yasb>/matugen/apply.ps1 -Scheme <s> -Mode <m>`.
- **Panels**: `launcherOnHover` switch; "Notification pop-ups" `toastTimeout`: Off 0 / Short 4000 / Normal 6000 /
  Long 10000; "Screen recorder" `recorder`: "NVIDIA · Alt+F9" / "OBS Studio" (+ password field, `echoMode Password`,
  saved on editing finished to `obsPassword`, shown only for OBS).
- **System**: "Screens" Main screen / Every screen -> rewrites `config.yaml`: regex
  `/(screens:\s*\n\s*- )(?:"\*"|primary)/g` -> `$1"*"` or `$1primary` (all four bars); YASB reloads -> guide comes
  back on the same page via `resume`. "Check for YASB updates" switch -> `/^update_check:\s*(true|false)/m`.
  "Hide Windows' taskbar" switch -> taskbar.ps1 `-AutoHide on|off`. "Start with komorebi" (only if komorebi found),
  multi-select `komorebiWith`: whkd, masir, komorebi-bar(`bar`).
- **Shortcuts**: for `launcherHotkey` "Launcher", `wallpapersHotkey` "Wallpapers", `sessionHotkey` "Session menu",
  `dashboardHotkey` "Dashboard": a recorder field (h34, radius h/2; focused: `accent a0.16` + 1 px `accent` border;
  hover `text a0.10`; else `fieldColor`; `keyboard` icon 16 px; text 12 px - 600 showing `keyText(value)` or "Off",
  400 "Press the keys… Backspace turns it off, Escape leaves it" while focused, or a problem in `critical`).
  Click focuses. Key press: Esc -> leave; Backspace (no modifiers) -> "" (off); bare modifiers ignored; key name
  via `keyName` (a-z, 0-9, f1-f24, space tab enter delete insert home end pageup pagedown left up right down pause
  printscreen semicolon equal comma minus period slash backquote bracketleft backslash bracketright quote) else
  "YASB can't use that key"; no modifier and not an F key -> "Hold Alt, Ctrl, Shift or Win with it"; same combo
  used by another shortcut -> "Already the <name>'s"; else save `win+ctrl+alt+shift+<key>` order (modifiers in that
  order) and leave. Display: each part capitalised and joined with "+" ("alt+shift+u" -> "Alt+Shift+U").
  Pill `restart_alt` U+F053 "Restore the defaults" (enabled when any differs) -> defaults
  `alt+space`, `alt+shift+u`, `alt+w`, `""`. Note: a working global hotkey fires instead of being recorded.

## 5. Data sources / scripts (all `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File ...`)
| script | when | output | native equivalent |
|---|---|---|---|
| `setup-check.ps1 [-Engine <dir>]` | every open, "Check again", after fonts/sensors install | JSON `{komorebi, whkd, glazewm, leopardwm, matugen, wallpaperEngine, pawnio, sensors, cpuTemp, fonts}` booleans: `Get-Command komorebic/whkd/glazewm/lwm/matugen`, `%ProgramFiles%\glzr.io\GlazeWM\glazewm.exe`, `%USERPROFILE%\.cargo\bin\matugen.exe`, `<engine>\wallpaper64.exe`, `%ProgramFiles%\PawnIO\PawnIOLib.dll`, `%ProgramFiles%\yasbelestia\sensors.ps1`, `...\cpu-temp.ps1`, fonts via InstalledFontCollection | `SearchPathW`/walk `PATH` for the exes, `Path::exists`, DirectWrite system collection `FindFamilyName` |
| `taskbar.ps1 [-AutoHide on|off]` | every open (read), System switch | JSON bool: auto-hide on. Set: `SHAppBarMessage(ABM_SETSTATE=10, {hWnd=FindWindow("Shell_TrayWnd"), lParam = 1 (ABS_AUTOHIDE) or 2 (ABS_ALWAYSONTOP)})`; Get: `ABM_GETSTATE=4 & 1` | same calls via `windows` crate |
| `install-fonts.ps1` | see 3 and Theme.md 5 | JSON number installed | embed fonts / private collection |
| `../FrameDashboard/sensors.ps1 -Install` | Extras button | none (elevates itself) | keep the script; `ShellExecuteW` |
| `../../matugen/apply.ps1 -Scheme -Mode` | Colours | "scheme mode" | Theme.md pipeline |
| file reads | `manifest.json`, `changelog.json`, `config.yaml` via YASB FileStore (UTF-8 with BOM tolerated) | | `std::fs` + serde_json |
| clipboard | "copy fix" pills | | `OpenClipboard`/`SetClipboardData(CF_UNICODETEXT)` |

Holidays (singleton used by calendars, not the guide itself): country = 2nd part of the Qt locale name
(`en_MY` -> `MY`); `GET https://date.nager.at/api/v3/PublicHolidays/<year>/<CC>`, keep `global` ones as
`{date, name: localName || name}`; cache in `holidays.json` keyed `"<CC>-<year>"` (current file: `{"MY-2026":[]}`);
status 0/5xx -> retry next time; 204/404 -> cached empty.

## 6. Persisted settings
`%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (YASB DataFolder for this theme;
written atomically via `.tmp` + replace, UTF-8, `JSON.stringify(obj, null, 2)` of **all** keys on every `set`).
Current content:
```json
{ "units": "metric", "clock": "auto", "scheme": "scheme-smart", "schemeMode": "dark", "recorder": "nvidia",
  "obsPassword": "", "wallpaperSource": "auto", "wallpaperFolder": "", "taskbar": true, "workspaceIcons": true,
  "hideEmptyWorkspaces": true, "virtualDesktops": true, "komorebiWith": ["whkd"], "launcherOnHover": false,
  "toastTimeout": 6000, "seenVersion": 3, "resume": "", "mediaPinned": false, "launcherHotkey": "alt+space",
  "wallpapersHotkey": "alt+shift+u", "sessionHotkey": "alt+w", "dashboardHotkey": "" }
```
Defaults (ThemeSettings.qml): units metric, clock auto, recorder nvidia, obsPassword "", wallpaperSource auto,
wallpaperFolder "", scheme scheme-smart, schemeMode dark, taskbar **false**, workspaceIcons true,
hideEmptyWorkspaces **false**, virtualDesktops true, komorebiWith ["whkd"], launcherOnHover false, toastTimeout 6000,
seenVersion 0, resume "", mediaPinned false, hotkeys as above. Loading keeps a saved value only if its JS type
matches the default's. `use24Hour = clock=="auto" ? (Windows short time format contains "H") : clock=="24h"`.
Legacy migration (once): `%LOCALAPPDATA%\YASB\yasbelestia.json`, `yasbelestia-settings.json`,
`yasbelestia-media-pin.txt`, `yasbelestia-holidays.json`, `matugen/scheme.txt` ("<scheme> <mode>") are merged in and
deleted. Holidays cache: `...\FrameWelcome\holidays.json`. Also edits `~/.config/yasb/config.yaml` (screens,
update_check).

Native: keep reading/writing the same settings.json path (so YASB and the native bar share settings during the
transition) with serde, atomic write (`.tmp` + `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`), watch it for external
changes. "Screens"/"update_check" should become the native app's own config instead of YASB's config.yaml.

## 7. Edge cases
- Non-primary instances do nothing (no timers, no Connections).
- Fonts already installed but YASB started before they existed: the guide loads them from file paths via FontLoader.
- Pressing → while typing in a text field moves the caret, not the page (focus is in the field).
- `resume` survives a YASB restart caused by the guide's own config.yaml edits.
- `changesSince = 0` from the bar menu -> "What's New" lists all versions.
- Shortcut recorder can't record a combination that is currently registered (the global hotkey eats it).
- The weather service only exists while the guide is visible (Loader active: guide.visible).
- For the native port the whole guide is large; minimum viable: Settings page (sections + cards) and What's New;
  the font-install phase can be dropped if fonts are embedded.
