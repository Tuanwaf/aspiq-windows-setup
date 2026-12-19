# FrameUtilities — reimplementation spec

Source: `~/.config/yasb/widgets/FrameUtilities/FrameUtilities.qml` (885 lines), `PomodoroTimer.qml` (singleton, from
the amnweb.pomodoro addon), `pomodoro.ini`, `qmldir`, the drawer `layouts/FrameDrawer.qml`, the theme settings
`widgets/FrameWelcome/ThemeSettings.qml`, and YASB's backends (`core/qmltypes/Yasb/plugins.qmltypes` + strings of
the compiled `core/services/*`).

## 1. Purpose and placement

Caelestia's utilities: a **control centre** like Windows' quick settings (9 tiles + battery line), an **Updates**
card, a **Power mode** card and a **Pomodoro** card, in a drawer that grows leftwards out of the **lower end of the
right border bar** (`frame-right`, `edge: right`, 10 px thick, widget in the **bottom** slot).

Nothing is drawn on the bar: the widget takes `implicitWidth = bar.width` (10) and `implicitHeight = hoverLength`
(**160**) as its hover box. Hovering it opens the drawer.

## 2. Properties

| property | value |
|---|---|
| hoverLength | 160 |
| toggleSize | 48 |
| recorder | `ThemeSettings.recorder` (`"nvidia"` now; `"obs"` or `"windows"`) |
| obsPassword | `ThemeSettings.obsPassword` |
| recording | false (local flag) |
| cardColor | `card` |
| offColor | `control` |
| onColor | `accent` |
| textColor | `text` |
| secondaryColor | `textSecondary` |
| textOnAccentColor | `textOnAccent` |
| font | Rubik (`theme.popup.font.family`), 12 px |
| iconFont | Material Symbols Rounded (`theme.popup.iconFont.family`), 18 px, weight 400 |

Theme tokens (`themes/matugen.qml`, see `src/theme.rs`), from the wallpaper seed's HSL (H,S,L):
`bg = hsl(H, S, min(L, S<0.08 ? 0.21 : 0.26))`, `tint = hsl(H, S*0.55, 0.9)`.
`text = accent = tint` (≈ #DEE5ED now), `textSecondary = tint@0.78`, `textOnAccent = bg` (≈ #224162),
`card = darker(bg,1.45)` (≈ #172D44), `control = darker(bg,1.25)` (≈ #1B344E), `controlHover = darker(bg,1.12)`
(≈ #1E3A57), `success = #78e278`. `darker(c,f)` = RGB/f. `Qt.lighter(c, f)` (used for hover on accent buttons):
HSV value × f; if that exceeds 1, Qt clamps V to 1 and lowers saturation by the excess (for the near-white accent
this makes it whiter).

Glyph codepoints (resolved from the installed MaterialSymbolsRounded.ttf ligatures):
wifi E63E, wifi_off E648, bluetooth E1A7, bluetooth_disabled E1A9, do_not_disturb_on E15C, mic E029, mic_off E02B,
dark_mode E51C, light_mode E518, screen_record F679, coffee EFEF, screenshot_region F7D2, settings E8B8,
battery_charging_full E1A3, battery_full E1A4, expand_more E5CF, expand_less E5CE, refresh E5D5, palette E3B7,
restart_alt F053, window F088, inventory_2 E1A1, deployed_code F720, close E14C, play_arrow E037, pause E034,
skip_next E044.

## 3. Drawer

`FrameDrawer { bar; align: "end"; keepOpen: zoneHover.hovered; title: "Frame Utilities" }`, other defaults:
`endMargin 40`, `fillet 18`, `cornerRadius 24`, `padding 16`, `spatialDuration 450`, `spatialCurve
[0.38,1.21,0.22,1]`, `fadeDuration 220`, `closeDelay 80`, `hoverMargin 16`, `barHoldsOpen true`, panel colour =
bar colour (`background`).

- Along the bar: window height = `ceil(length + 2*18)`, `length = contentHeight + 32`; window
  `y = bar.top + bar.height − 40 + 18 − windowHeight`, i.e. the panel's straight part ends 40 px above the bar's
  bottom end (fillet curving below it). Depth (across) `targetDepth = contentWidth + 32`; window width
  `ceil(targetDepth*1.15)`, `x = bar.left − width`.
- Open: `reveal` 0→1 450 ms bezier (0.38,1.21,0.22,1) and contents opacity 0→1 220 ms bezier (0.2,0,0,1). Close:
  247.5 ms / 132 ms bezier (0.05,0.7,0.1,1). Shadow black 0.5, blur 0.8, blurMax 24. Outline with 18 px fillets into
  the bar and 24 px outer corners. Full behaviour in the FrameDrawer spec.
- Opens on hover of the 160 px zone (`open(false)`, unpinned, no focus); stays open while the zone is hovered, the
  pointer is on the panel (+16 px), or the pointer is on the bar alongside the panel (±16 px) and this drawer is the
  bar's `lastOpened`; closes 80 ms after none hold. Press outside the panel body (in the drawer window) closes it.
- The Screenshot and Settings tiles call `drawer.close()` before launching.
- Since the content grows/shrinks (updates list opens, tiles hide), the drawer re-places on size change.

## 4. Content layout

Root: `ColumnLayout { spacing: 10 }` with four cards, each a `Rectangle` (fillWidth) radius **18**, colour `card`,
inner layout with margins **14** (implicit height = inner + 28).

Width: the control card's `implicitWidth: 360`; the Pomodoro card's implicit width = its row + 28; the column takes
the widest, all cards fill it. Normally **360**.

### 4.1 Control centre card
Inner `ColumnLayout` spacing **14**:

**Tile grid**: `GridLayout` columns **3**, columnSpacing 10, rowSpacing 10. Invisible tiles are skipped and the rest
reflow. All tiles have `fillWidth` and `preferredWidth: 1` → equal columns: (360 − 28 − 2*10)/3 = **104 px**.

Tile = `ColumnLayout` (spacing 4, top-aligned):
- button: fillWidth x **48**, radius **12**;
  colour: on → `accent` (hovered: `Qt.lighter(accent, 1.1)`); off → `control` (hovered: `controlHover`);
  `ColorAnimation` 150 ms (linear). Scale 0.95 while pressed, `Behavior on scale` 120 ms (linear).
  Glyph centred, **20 px**, `textOnAccent` when on, `text` when off. Hand cursor. Tap → `clicked()`.
- name: Label 11 px, centred, elided, colour `text`.
- status (only if non-empty): Label 10 px, centred, elided, `textSecondary`, `topMargin: -3`.

Tiles in order:

| # | visible when | glyph | name | status | on | click |
|---|---|---|---|---|---|---|
| 1 | `wifi.available` | enabled ? wifi : wifi_off | Wi-Fi | !enabled ? "Off" : primary.kind=="wifi" ? primary.ssid : "Not connected" | wifi.enabled | `wifi.setEnabled(!enabled)` |
| 2 | always | radioOn ? bluetooth : bluetooth_disabled | Bluetooth | !radioOn ? "Off" : first connected device's name ?? "On" | radioOn | `bluetooth.setRadio(!radioOn)` |
| 3 | `dnd.available` | do_not_disturb_on | Do not disturb | on ? "On" : "Off" | dnd.status == "alarms" | `dnd.setStatus(on ? "priority" : "alarms")` |
| 4 | `microphone.available` | muted ? mic_off : mic | Microphone | muted ? "Muted" : "On" | !muted | `microphone.toggleMute()` |
| 5 | always | dark ? dark_mode : light_mode | Dark mode | dark ? "On" : "Off" | windowsTheme.dark | `windowsTheme.toggle()` |
| 6 | always | screen_record | Record | on ? "Recording" : recorder=="obs" ? "OBS" : "NVIDIA" | obs ? obs.recording.active : recording | see 5.6 |
| 7 | always | coffee | Keep awake | running ? "On" : "Off" | awake.running | running ? kill : run |
| 8 | always | screenshot_region | Screenshot | "" | false | close drawer, `explorer.exe ms-screenclip:` |
| 9 | always | settings | Settings | "" | false | close drawer, `explorer.exe ms-settings:` |

**Battery row** (visible `battery.available`): `RowLayout` spacing 6: glyph (`battery_charging_full` if charging
else `battery_full`) 16 px `textSecondary`; Label 11 px `textSecondary`: `percent + "%" + (timeNatural ? " · " +
timeNatural : "")`.

### 4.2 Updates card
Inner `ColumnLayout` spacing 10, with local state: `shownMax = 4`, `busy = updates.checking || themeCheck.running`,
`waiting = updates.count + (themeUpdate ? 1 : 0) + (updates.restartRequired ? 1 : 0)`, `open = false` (collapsed by
default), `listed = open && waiting > 0`.

Header `RowLayout` spacing 8:
- "Updates": 13 px, weight 600, `text`.
- status (fillWidth, 11 px, elided): `busy ? "Checking…" : waiting > 0 ? "<waiting> waiting" : checked > 0 ?
  "Up to date · <time, locale short format>" : "Not checked yet"`; colour `accent` when waiting > 0, else
  `textSecondary`.
- expand glyph (visible waiting > 0): `expand_less`/`expand_more` 18 px, `textSecondary` → `text` on hover, hand
  cursor, tap toggles `open`.
- refresh glyph: `refresh` 18 px, `textSecondary` → `text` on hover, opacity 0.4 while busy; tap (disabled while busy)
  → `updates.check("")` and `themeCheck.run()`.

**UpdateRow** (`RowLayout` fillWidth, spacing 10):
- source glyph 18 px `textSecondary`;
- `ColumnLayout` (fillWidth, spacing 0): name Label 12 px elided; detail Label 10 px `textSecondary` elided (if
  non-empty);
- skip cross (only when `skippable`): `close` 16 px, `textSecondary` → `text` hover, hand cursor, tooltip
  "Skip this version" after 500 ms; tap → `skip()`;
- action button: height 26, radius 13, width = label + 20, colour `accent` (hover `Qt.lighter(accent,1.1)`); label
  11 px weight 600 `textOnAccent`, default text "Install"; tap → `install()`.

Rows shown when `listed`, in order:
1. theme update (if `themeUpdate`): glyph `palette`, name "yasbelestia", detail "Replaces the config folder after a
   backup; YASB restarts", action "Update" → `cmd.exe /k "yasbc addons update ashbornxs.yasbelestia"` (new console).
2. restart (if `updates.restartRequired`): glyph `restart_alt`, "Restart to finish installing", detail
   "Windows Update", action "Open" → `updates.install("windows", [])` (= opens `ms-settings:windowsupdate`).
3. the first 4 of `updates.updates`: glyph by source (`windows` → `window`, `scoop` → `inventory_2`, else
   (`winget`) → `deployed_code`); name; detail = windows: `[category, kb, downloaded ? "downloaded" : ""]` non-empty
   parts joined " · "; others: `"<installedVersion> → <availableVersion>"`; skippable; install →
   `updates.install(source, [id])`; skip → `updates.skip(source, id)`.
4. footer (when listed and `updates.count > 1`), `RowLayout` spacing 8: Label 11 px `textSecondary` fill:
   `count > 4 ? "and <count−4> more" : ""`; button height 26 radius 13, colour `control` (hover `controlHover`), label
   "Update all (<count>)" 11 px weight 600 `text`; tap → for each source with count > 0:
   `updates.install(source.id, ids of that source's updates)`.

### 4.3 Power mode card (visible `PowerModes.supported`)
Inner `ColumnLayout` spacing 10: "Power mode" 13 px weight 600; `RowLayout` spacing 6 of one pill per
`PowerModes.modes` (order: efficiency, balanced, performance): fillWidth (equal), height 32, radius 16; colour
current → `accent`, hovered → `controlHover`, else `control` (no animation); label centred 12 px: "Efficiency" /
"Balanced" / "Performance", `textOnAccent` weight 600 when current else `text` weight 400. Current = `id ===
PowerModes.acModeId`. Tap → `PowerModes.setMode(id, "ac")`.

### 4.4 Pomodoro card
`RowLayout` (margins 14, spacing 14):
1. Ring, 64x64:
   - track: circle centre (32,32), radius 28, stroke 5, round caps, colour `control`, no fill.
   - progress: arc from −90° (12 o'clock) sweeping clockwise `360 * max(0.001, progress)`, stroke 5, round caps,
     colour `accent` in focus, `success` in breaks. (At 0 progress a dot remains thanks to 0.001 + round caps.)
   - centre text: `M:SS` (`floor(s/60) + ":" + pad2(s%60)`), 13 px, weight 600.
2. `ColumnLayout` fillWidth, spacing 2:
   - phase title 13 px 600: "Focus" / "Short break" / "Long break".
   - 11 px `textSecondary`: focus → `"Session <min(cycle+1, N)> of <N>"`; break → `"<min(cycle, N)> of <N> done"`
     (N = sessionsBeforeLongBreak = 4).
   - 11 px `textSecondary`: `"Today: <sessionsToday> · <round(focusSecondsToday/60)> min"`.
3. Three **Toggle** buttons, 48x48 each:
   - radius `on ? 24 : 14`, `Behavior on radius` 250 ms bezier (0.2,0,0,1); colour `on ? accent : hovered ?
     controlHover : control`, `ColorAnimation` 150 ms; glyph 18 px, `textOnAccent` when on else `text`; hand
     cursor; tooltip (separate popup window) with the name after 600 ms hover.
   - play/pause: glyph `pause` when running else `play_arrow`; name "Pause"/"Start"; on = running; → `toggle()`.
   - skip: `skip_next`, "Skip" → `skip()`.
   - reset: `restart_alt`, "Reset"; enabled only when `started`, opacity 0.4 when disabled (kept visible so width
     doesn't change) → `reset()`.

## 5. Behaviour and data sources

### 5.1 Wi-Fi — `WifiNetworks` + `NetworkConnections`
`available`/`enabled` from WinRT `Windows.Devices.Radios` (`Radio.GetRadiosAsync()`, kind WiFi, `State`,
`StateChanged`); `setEnabled` = `Radio.RequestAccessAsync()` then `SetStateAsync(On|Off)`. SSID from
`NetworkConnections.primary` (`kind`, `ssid`): WinRT `NetworkInformation.GetInternetConnectionProfile()`,
`WlanConnectionProfileDetails.GetConnectedSsid()`, re-read on `NetworkStatusChanged`.

### 5.2 Bluetooth — `BluetoothMonitor`
`radioOn` via WinRT `Radio` (kind Bluetooth) + `StateChanged`; `setRadio` = `SetStateAsync`. `devices` (connected
first) from `BluetoothFindFirstDevice` (classic) + `BluetoothLEDevice` (LE) with `ConnectionStatusChanged`. Note the
tile reads `bluetooth.devices.find(d => d.connected)` but `devices` is only populated while `watching` is true (set
by FrameStatus's popout), so the status usually shows "On" rather than the device name — faithful behaviour; a port
may use the always-maintained `connected` list instead (ambiguous intent).

### 5.3 Do not disturb — `DoNotDisturb`
`status`: "disabled" | "priority" | "alarms" | "unknown"; `available` = status ≠ unknown. YASB reads/writes
Windows' Focus Assist profile with the undocumented COM `IQuietHoursSettings` (`CLSID_QuietHoursSettings`,
`CLSCTX_LOCAL_SERVER`): `get_UserSelectedProfile` / `put_UserSelectedProfile` with the ids
`Microsoft.QuietHoursProfile.Unrestricted` (disabled), `Microsoft.QuietHoursProfile.PriorityOnly` (priority),
`Microsoft.QuietHoursProfile.AlarmsOnly` (alarms). Changes are pushed through the WNF state
`WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED` (`ntdll!RtlSubscribeWnfStateChangeNotification`).
Commonly published GUIDs: CLSID `{f53321fa-34f8-4b7f-b9a3-361877cb94cf}`, IID `{6bff4732-81ec-4ffb-ae67-b6c1bc29631f}`;
WNF state id for the profile change: look it up (e.g. in YASB's `core/utils/win32/undocumented`, or published WNF
name tables) — **verify all three on this Windows build** (26300). Fallback: poll every few seconds.
Semantics in this theme: FrameToasts keeps Windows on "priority" (hides native banners); the tile switches
priority ↔ alarms; "alarms" also silences the theme's own toasts. The tile never sets "disabled".

### 5.4 Microphone — `AudioInput`
Default capture endpoint (`GetDefaultAudioEndpoint(eCapture, eConsole)`) `IAudioEndpointVolume::GetMute/SetMute`,
change callback via `RegisterControlChangeNotify`, device changes via `IMMNotificationClient`. `available` = a
default capture device exists.

### 5.5 Dark mode — `WindowsTheme`
`dark` = `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme == 0` (followed live
through Qt's `colorSchemeChanged`). `toggle()` writes both `AppsUseLightTheme` and `SystemUsesLightTheme` (REG_DWORD,
0 = dark, 1 = light) and broadcasts `SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, "ImmersiveColorSet")`.
Rust: `RegSetKeyValueW` + `SendNotifyMessageW`; watch with `RegNotifyChangeKeyValue` or `WM_SETTINGCHANGE`
("ImmersiveColorSet") on any top-level window.

### 5.6 Record tile
- `recorder === "obs"`: `ObsStudio { password }` (created only then). obs-websocket v5 over `ws://localhost:<port>`
  (YASB's default host `localhost`; port default not recoverable from the binary, obs-websocket's default is
  **4455**). Hello/Identify (auth = base64(sha256(base64(sha256(password + salt)) + challenge))), subscribes to
  events; state from `GetRecordStatus` and `RecordStateChanged` (`outputActive`, `outputState`), polled every
  `POLL_MS`, reconnect every `RETRY_MS` while OBS is closed. Tile on = `recording.active`; click → request
  `ToggleRecord`.
- otherwise: flips the local `recording` flag and runs a hidden PowerShell (`-NoProfile -NonInteractive
  -WindowStyle Hidden -EncodedCommand …`) that defines `keybd_event` and presses:
  - `nvidia`: Alt (VK 18) down, F9 (VK 120) down, sleep 60 ms, F9 up, Alt up (flags 2 = KEYEVENTF_KEYUP).
  - any other value (`windows`): Win (VK 91) down, Alt (18) down, R (82) down, sleep 60 ms, R up, Alt up, Win up.
  The flag can drift from reality (not reported by NVIDIA/Game Bar).
  Rust: `SendInput` with the same sequence and a 60 ms gap. (Synthetic input: user preference is to ask before
  *testing* it on the desktop.)
- Status text shows "NVIDIA" for the `windows` recorder too (QML only distinguishes obs) — faithful quirk.

### 5.7 Keep awake
`Process` running `powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand <b64>`, decoded:
```
$k = Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, uint f, System.UIntPtr e); [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint f);' -Name K -Namespace Y -PassThru; while ($true) { [void]$k::SetThreadExecutionState(0x80000003); Start-Sleep -Seconds 30 }
```
On = process running; click while on → kill. Rust: a dedicated thread that calls
`SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)` (0x80000003) and parks; to stop,
call `SetThreadExecutionState(ES_CONTINUOUS)` on that same thread and exit (the state is per thread). Or
`PowerCreateRequest` + `PowerSetRequest(PowerRequestDisplayRequired / SystemRequired)`. Not persisted: off after
restart.

### 5.8 Screenshot / Settings
`explorer.exe ms-screenclip:` (Snipping Tool overlay, like Win+Shift+S) and `explorer.exe ms-settings:`; both after
`drawer.close()`. Natively `ShellExecuteW(…, "ms-screenclip:", …)`.

### 5.9 Battery — `BatteryMonitor`
`data.percent`, `data.charging`, `data.timeNatural` (humanize-style words, e.g. "2 hours", "" without estimate).
YASB: `GetSystemPowerStatus` + battery IOCTLs, polled. Rust: `GetSystemPowerStatus` (BatteryLifePercent,
BatteryFlag & 8 = charging, BatteryLifeTime seconds) or WinRT `Battery.AggregateBattery`.

### 5.10 Updates — `AvailableUpdates` + theme check
`AvailableUpdates` (defaults for `windowsUpdate`, `winget`, `scoop`, intervals and `exclude` are not set here; not
recoverable from the binary — each source checked "on its own interval", first check after a short delay, nothing
shown before a source's first check). Exposes `sources` [{id, count, …}], `updates` [{source, id, name,
installedVersion, availableVersion, category, kb, downloaded, …}], `count`, `restartRequired`, `checking`,
`checked` (QDateTime of the latest check), `skipped`; `check(source)` ("" = all), `install(source, ids)`,
`skip(source, id)`, `restore(source, id)`.
- Windows Update: COM `Microsoft.Update.Session` → `CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0")`;
  per update: Title, `KBArticleIDs`, `Categories` (UpdateClassification), `MsrcSeverity`, `IsDownloaded`,
  `Identity.UpdateID`; restart from `Microsoft.Update.SystemInfo.RebootRequired`. Install = open
  `ms-settings:windowsupdate`.
- winget: runs `winget upgrade --include-unknown --accept-source-agreements --disable-interactivity` in a **wide
  ConPTY** (piped output truncates columns), strips ANSI escapes, parses the table by header word start columns
  (handles wide CJK chars). Install: new console `powershell.exe -NoLogo -NoProfile -Command "<script>"` where the
  script sets `$Host.UI.RawUI.WindowTitle = 'YASB: winget updates'`, and per package
  `Write-Host '>> Upgrading <name>' -ForegroundColor Cyan; winget upgrade --id <id> --exact
  --accept-source-agreements --accept-package-agreements --disable-interactivity`, then `Write-Host ''; Read-Host
  'Done. Press Enter to close'` (`CREATE_NEW_CONSOLE`); when the terminal exits, that source is checked again.
- Scoop: `scoop update` then `scoop status` (scoop on PATH or `%USERPROFILE%\scoop\shims\scoop.cmd`), table parsed by
  the dashed line; held apps skipped. Install terminal title 'YASB: Scoop updates', `scoop update <name>`.
- Skipped versions persisted in `%LOCALAPPDATA%\YASB\services\updates\skipped.json`, format
  `{"<source>": {"<id>": {"name": "...", "version": "<skipped availableVersion>"}}}` (current content has two winget
  entries); a newer version shows again.
- Theme update: `Process themeCheck { command: ["yasbc","addons","update"]; interval: 21600000 (6 h); timeout:
  120000 }`; `themeUpdate = output contains "ashbornxs.yasbelestia"`. Whether `interval` also runs it at startup is
  not explicit (YASB's Process doc implies periodic runs; likely an immediate first run).
  **For the native bar** this row (and `yasbc`) is about updating the YASB theme; it is moot once YASB is replaced —
  recommend dropping it (or replacing it with the native app's own update check). Ask the user.

### 5.11 Power modes — `PowerModes` (singleton)
`modes` [{id: efficiency|balanced|performance, name}], `acModeId`, `dcModeId`, `supported`, `setMode(id, "ac"|"dc")`.
YASB: `powrprof!PowerGetUserConfiguredACPowerMode` / `PowerSetUserConfiguredACPowerMode` (and DC) with the overlay
GUIDs: best efficiency `961CC777-2547-4F9D-8174-7D86181B8A7A`, balanced `00000000-0000-0000-0000-000000000000`,
best performance `DED574B5-45A0-4F42-8737-46345C09C238` (confirmed in YASB's strings). `supported` requires the API
to exist and the active scheme's personality (`PowerReadACValueIndex(scheme, NO_SUBGROUP
fea3413e-7e05-4911-9a71-700331f1c294, GUID_POWERSCHEME_PERSONALITY)`) to be Balanced — the modes don't exist on
High performance / custom plans. Rust: `GetProcAddress` for those exports (not in all SDK headers);
`PowerGetActiveScheme`/`PowerReadACValueIndex` are in `windows::Win32::System::Power`. Alternatively
`PowerGetEffectiveOverlayScheme`/`PowerSetActiveOverlayScheme` (undocumented, older).
The card only sets the **AC** mode; on battery the DC mode is unchanged and the highlight still shows the AC one.

### 5.12 Pomodoro — `PomodoroTimer` singleton
Settings (from the first attached widget; here FrameUtilities' `pomodoro.settings`): `focusMinutes 25`,
`shortBreakMinutes 5`, `longBreakMinutes 15`, `sessionsBeforeLongBreak 4`, `autoStartBreaks true`,
`autoStartFocus false`, `toast true`, `sound true`, `soundFile` (empty url → YASB's default sound).
Persisted state (QSettings INI, `location: Qt.resolvedUrl("pomodoro.ini")` =
`%USERPROFILE%\.config\yasb\widgets\FrameUtilities\pomodoro.ini`, section `[General]`), current content:
```
[General]
cycle=0
phase=focus
sessions=0
remaining=-1
endsAt=0
day=
running=false
focusSeconds=0
```
Keys: `phase` ("focus"|"short"|"long"), `running` (bool), `endsAt` (ms since epoch, real), `remaining` (seconds left
of a paused part; −1 = not started), `cycle` (focus sessions since the last long break), `day` ("yyyy-MM-dd" of the
counters), `sessions`, `focusSeconds`. Written on every change (QSettings syncs lazily, roughly immediately). The
port can keep the same file (keep it beside the YASB config for continuity, or move it and import once — decide).

Derived: `now` (ms, updated each second while running and on start); `duration = 60 * minutes(phase)`;
`secondsLeft = running ? max(0, ceil((endsAt − now)/1000)) : remaining < 0 ? duration : min(remaining, duration)`;
`progress = duration > 0 ? 1 − secondsLeft/duration : 0`; `started = running || remaining >= 0`;
`countsToday = day == today(now)`; `sessionsToday = countsToday ? sessions : 0`; same for `focusSecondsToday`.

Ticker: 1000 ms repeating, runs while `running`, triggered on start: `now = Date.now()`; if `now >= endsAt` →
`finish(now − endsAt < 60000)`.
- `start()`: `now = Date.now(); endsAt = now + secondsLeft*1000; running = true`.
- `pause()`: `remaining = secondsLeft; running = false`.
- `toggle()`: running ? pause : start.
- `reset()`: `running = false; remaining = −1` (phase and cycle kept).
- `moveTo(next, run)`: `running = false; phase = next; remaining = −1; if run: start()`.
- `skip()`: `run = running; if phase == "long": cycle = 0; moveTo(phase == "focus" ? "short" : "focus", run)`
  (skipping focus never counts it, and never goes to a long break).
- `finish(onTime)`: if focus → `cycle += 1`, `countFocus(duration)` (resets the day counters if the date changed,
  then `sessions += 1`, `focusSeconds += duration`), `next = cycle >= 4 ? "long" : "short"`; if long → `cycle = 0`,
  next focus; short → next focus. `autoStart = next == "focus" ? autoStartFocus : autoStartBreaks`. If onTime:
  announce. `moveTo(next, onTime && autoStart)`. If onTime emit `ended(done, next)`.
  A part that ended more than 60 s ago (e.g. while YASB was closed) is finished silently and not auto-started.
- `announce(done, next)`: title `done == "focus" ? "Focus done" : "Break's over"`; message `next == "long" ? "Time for
  a long break, 15 minutes" : next == "short" ? "Time for a short break, 5 minutes" : "Time to focus"`;
  `Notifier.toast(title, message)` (a Windows toast under YASB's name/icon — FrameToasts then shows it as a card);
  `Notifier.playSound("")` → `winsound.PlaySound(<YASB>\assets\sound\notification01.wav, SND_FILENAME | SND_ASYNC |
  SND_NODEFAULT)`.
  Rust: `PlaySoundW` with a bundled WAV (copy `notification01.wav` or pick another); for the toast either show the
  card directly in the native toast drawer, or send a real toast with `Windows.UI.Notifications.ToastNotificationManager
  ::CreateToastNotifierWithId(<AUMID>)` — requires an AUMID registered (Start-menu shortcut with
  `System.AppUserModel.ID`, or `HKCU\Software\Classes\AppUserModelId\<AUMID>` with DisplayName/IconUri).

## 6. Interactions summary

| input | action |
|---|---|
| hover the bottom 160 px of the right bar | open drawer (hover mode) |
| leave zone + panel + bar-alongside | close after 80 ms |
| press in drawer window outside the panel | close |
| tile click | as table 4.1 |
| updates expand glyph | toggle list |
| refresh glyph | `updates.check("")` + `yasbc addons update` (disabled while busy) |
| row "Install"/"Update"/"Open" | install that item (terminal / settings) |
| row cross | skip this version (persisted) |
| "Update all (N)" | one terminal per source with all its ids |
| power mode pill | set AC power mode |
| play/pause, skip, reset | Pomodoro |
| hover tile/toggle | colour change, tooltip after 600 ms (toggles only; tiles have no tooltip) |

No right-click, scroll or keyboard handling.

## 7. Config / persisted settings
- `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (ThemeSettings, JSON, 2-space
  indent): `recorder` ("nvidia"), `obsPassword` (keep secret), `toastTimeout` etc. Written by the welcome guide.
- `pomodoro.ini` as above (read/write).
- `%LOCALAPPDATA%\YASB\services\updates\skipped.json` (read/write).

## 8. Edge cases and gotchas
- Tiles 2 (Bluetooth), 5–9 are always visible; a PC without Bluetooth still shows the Bluetooth tile (radio reads off).
- `Qt.lighter(accent, 1.1)` on a near-white accent → whiter, low-saturation colour; reproduce Qt's HSV algorithm.
- Tile press scale is around the tile button's centre (QML default transformOrigin = Center).
- `PomodoroTimer` survives widget reloads in YASB (singleton); in the port the timer must keep running while the
  drawer is closed (state is in the INI with an absolute `endsAt`, so restarts resume correctly).
- `"Session N of 4"` caps at 4; break label uses `cycle` which resets to 0 after a long break, so during a long break
  it reads "4 of 4 done" (cycle is reset only when the long break finishes).
- The updates header text uses the locale's short time format.
- The updates list hides when `waiting` drops to 0 even if `open` stays true.
- `recording` is local and resets on restart; the record tile may show the wrong state for NVIDIA/Game Bar.
- `awake` dies with the app (process child); natively, clear the execution state on exit.
- The theme-update row and `yasbc` are YASB-specific (see 5.10).
- `bluetooth.devices` empty unless watched (5.2).
- Power mode card hidden when the active plan isn't Balanced.
