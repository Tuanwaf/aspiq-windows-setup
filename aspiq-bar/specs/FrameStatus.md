# FrameStatus — reimplementation spec

Source: `~/.config/yasb/widgets/FrameStatus/FrameStatus.qml` (837 lines). YASB backends were read from the install's
`core/qmltypes/Yasb/plugins.qmltypes` (exact property and method names) and from the strings in the compiled
Python modules in `lib/library.zip` (`core/services/{volume,microphone,network,bluetooth,battery}`).

## 1. Purpose and placement

The status icons from Caelestia: sound, network, Bluetooth and battery, plus the FrameNotifications bell, stacked
vertically in one rounded "pill" on the **left bar** (48 px wide, `edge: left`). It sits in the **bottom** slot of
`frame-left`, in config order `FrameSystray`, **`FrameStatus`**, `FramePowerMenu`, `FrameClock` (the bar's padding of 12
and spacing of 14 between widgets come from `layouts/frame.qml`).

Every icon ("Part") has its **own popout**, shown in the bar's shared hover panel (`layouts/Popout.qml`, specced
elsewhere). The widget exposes `popoutParts: [soundPart, networkPart, bluetoothPart, batteryPart, notificationsPart]`.
`frame.qml`'s `popoutWidgetAt()` returns the first **visible** part with a `popout` whose rectangle contains the pointer,
so the panel opens beside that one icon (30x30 hit box) and moves from icon to icon as the pointer moves down the pill.

## 2. Bar visuals

Properties (defaults):

| property | value |
|---|---|
| iconSize | 16 (px) |
| itemSize | 30 |
| padding | 4 |
| pillColor | `card` |
| textColor | `text` |
| secondaryColor | `textSecondary` |
| tertiaryColor | `textTertiary` |
| accentColor | `accent` |
| textOnAccentColor | `textOnAccent` |
| trackColor | `hover` |
| font | family `theme.popup.font.family` = **Rubik**, pixelSize **12** |
| iconFont | family `theme.bar.iconFont.family` = **Material Symbols Rounded** (weight 400 from the theme) |

Theme tokens (from `themes/matugen.qml`; the seed `#93b7dd` changes with the wallpaper, see `src/theme.rs`). With
`H,S,L` = HSL of the seed, `bg = hsl(H, S, min(L, S<0.08 ? 0.21 : 0.26))`, `tint = hsl(H, S*0.55, 0.9)`:
`text = accent = tint` (≈ `#DEE5ED` for the current seed), `textSecondary = tint@0.78`, `textTertiary = tint@0.58`,
`textOnAccent = bg` (≈ `#224162`), `card = darker(bg,1.45)` (≈ `#172D44`), `hover = tint@0.10`,
`critical = #ffb4ab`, `success = #78e278`. `darker(c,f)` = each RGB channel / f.

### Pill
- `Rectangle`, centred in the widget (`anchors.centerIn`); the widget's implicit size = the pill's.
- width = 30 + 2*4 = **38**; height = 4 + 30*n + 4 where n = visible items (see below).
- radius = width/2 = **19** (a capsule).
- color `card`. No border, no shadow.
- Contents: a plain `Column` (spacing 0), centred, of 30x30 cells in this order:
  1. **Sound** — visible only while `audio.available` (a default output device exists).
  2. **Network** — always visible.
  3. **Bluetooth** — visible only while `bluetoothPresent` (see 5.4).
  4. **Battery** — visible only while `battery.available`.
  5. **Notifications** — always: a 30x30 `Item` with `FrameNotifications` centred in it (separate widget/spec,
     `specs/FrameNotifications.md`).
- Each Part = 30x30 with one glyph centred, 16 px Material Symbols, colour = the part's tint. No hover/pressed
  background on the bar icons themselves (the hover is signalled only by the popout opening).

### Glyphs (Material Symbols Rounded; codepoints resolved from the installed font's GSUB ligatures — rendering the
ligature name with DirectWrite also works, the font has `liga`)

| name | codepoint |
|---|---|
| volume_off | U+E04F |
| volume_mute | U+E04E |
| volume_down | U+E04D |
| volume_up | U+E050 |
| wifi | U+E63E |
| lan | U+EB2F |
| signal_cellular_alt | U+E202 |
| signal_disconnected | U+F239 |
| bluetooth | U+E1A7 |
| battery_charging_full | U+E1A3 |
| battery_full | U+E1A4 |
| battery_0_bar … battery_6_bar | U+EBDC, U+EBD9, U+EBE0, U+EBDD, U+EBE2, U+EBD4, U+EBD2 |
| mic / mic_off | U+E029 / U+E02B |
| music_note | U+E3A1 |
| tune | U+E429 |
| expand_more / expand_less | U+E5CF / U+E5CE |

(Several glyphs have more than one PUA codepoint mapped to the same outline; any of them is fine.)

### Per-icon glyph and tint

- **Sound** glyph `volumeGlyph(volume, muted)`:
  `muted ? volume_off : volume === 0 ? volume_mute : volume < 34 ? volume_down : volume < 67 ? volume_down : volume_up`
  (note: both middle ranges give `volume_down`; there is no `volume_up` until ≥ 67).
  Tint: `muted ? textTertiary : text`.
- **Network** glyph from `primary.kind`: `"wifi"` → `wifi`; `"ethernet"` or `"other"` → `lan`; `"mobile"` →
  `signal_cellular_alt`; anything else (`"none"`) → `signal_disconnected`. No signal-strength variants.
  Tint: `online ? text : textTertiary` where `online = primary.connectivity === "internet"`.
- **Bluetooth** glyph always `bluetooth`. Tint: `!radioOn ? textTertiary : connected.length > 0 ? accent : text`.
  (Since `accent == text` in this theme, connected vs. idle look identical — faithful port keeps both tokens.)
- **Battery** glyph: `charging ? battery_charging_full : percent >= 100 ? battery_full :
  "battery_" + Math.round(percent*6/100) + "_bar"` (0..6; JS `Math.round` rounds .5 up).
  Tint: `charging ? accent : (percent ?? 100) <= 15 ? critical : text`.

## 3. Popouts (contents of the shared panel)

The panel chrome (growth from the bar, fillet 18, corner radius 24, padding 16, spring, 500 ms spatial curve
`[0.38,1.21,0.22,1]`, fades 300/200 ms, close delay 80 ms, hover margin 16) is `Popout.qml`'s, specced separately.
What follows is the **content item** placed inside it; its implicit size drives the panel size. Each popout is a
`Component` that is **instantiated when shown** (so `Component.onCompleted` runs on each opening and local state such
as "apps list open" resets; whether Popout keeps a previous instance alive while fading is Popout's business).

### Shared sub-components

**Label**: Rubik 12 px, colour `text`, plain text, elide right.
**Glyph**: Material Symbols, 16 px, colour `text`.

**Header** (`RowLayout`, fillWidth, spacing 10) containing a `ColumnLayout` (spacing 0, fillWidth):
- title: Label 14 px, weight 600, `text`.
- subtitle (only if non-empty): Label 12 px, `textSecondary`, max width 240, elided.

**Section**: `Rectangle`, fillWidth, radius **14**, colour `text` at alpha **0.05**; a `ColumnLayout` inside with
margins **10** and spacing **6**; implicit size = column + 20 each way.

**Switch** (Windows-like): 40 x 22, radius 11.
- on: fill `accent`, no border. off: transparent fill, 1 px border `textSecondary` (the border colour is set in both
  states but width is 0 when on).
- knob: 12 x 12, radius 6, vertically centred; x = on ? width − 12 − 5 (= 23) : 5; colour on `textOnAccent`, off
  `textSecondary`. `Behavior on x`: 150 ms, cubic-bezier (0.2, 0, 0, 1) ("emphasized decelerate").
- Hand cursor on hover; tap → `toggled()` (the owner flips the real state; the visual follows the data, not the click).
- `enabled: false` disables input only — no visual change.

**Row** (list row): fillWidth, height **34**, radius **10**, implicit width = content + 20.
- background: `current ? accent@0.18 : hovered ? hover : transparent`. No animation.
- inner `RowLayout` margins left/right 10, spacing 10:
  - text: Label, fillWidth, max width 220; colour `current ? accent : text`; weight `current ? 600 : 400`.
  - detail (only if non-empty): Label 11 px, `textTertiary`.
- Hand cursor; tap → `clicked()`.

**SettingsLink**: Label "More settings", topMargin 4, colour `textSecondary` → `accent` and underlined while
hovered; hand cursor; tap → `explorer.exe ms-settings:<page>`.

**Level** (a horizontal 0–100 slider with a mute button) — `RowLayout`, fillWidth, preferredWidth **280**,
spacing `compact ? 8 : 10`; `button = compact ? 24 : 32`.
1. Mute button: circle `button` x `button`, radius button/2.
   - background: `muted ? critical@0.18 : hovered ? hover : transparent`.
   - glyph (if no image): 18 px; colour `muted ? critical : text`.
   - image (if `image` set, the app's icon): `compact ? 16 : 20` px square, sourceSize 40x40, opacity `muted ? 0.4 : 1`.
   - hand cursor; tap → `iconClicked()`.
2. Name label (only when `compact`): preferred width 80, 11 px, `textSecondary`, elided.
3. Track area: fillWidth, height `compact ? 18 : 24`.
   - track: full width, vertically centred, height `(pressed || hovered ? 8 : 6) − (compact ? 2 : 0)`, radius height/2,
     colour `hover` (trackColor). `Behavior on height` 120 ms, default (linear) easing.
   - fill: from x=0, width `max(trackHeight, knob.x + knob.width/2)`, same height/radius, colour
     `muted ? textTertiary : accent`.
   - knob: diameter `(pressed ? 16 : 14) − (compact ? 4 : 0)`, x = `(areaWidth − knob) * value/100`, vertically
     centred, colour `muted ? textTertiary : accent`. No animation on x or size.
   - input: hover enabled, hand cursor. Press → set; drag (while pressed) → set; set(x) =
     `round(clamp(x/width, 0, 1) * 100)` emitted as `moved(value)`. Wheel (mouse or touchpad): each wheel event
     `value ± 2` (sign of `angleDelta.y`, magnitude ignored), clamped 0..100.
4. Value label: preferred width 34, right-aligned, 11 px, `textSecondary`, text `value + "%"`.

**DevicePicker** (`ColumnLayout`, fillWidth, spacing 2):
- header: fillWidth, height 34, radius 10, background `hovered && devices.length > 1 ? hover : transparent`;
  inner row margins left 10 / right 8, spacing 8: Label (fillWidth, `textSecondary`, text = current device name or
  "No device"), and Glyph `expand_less`/`expand_more` (16 px, `textSecondary`) only when > 1 device.
  Cursor hand only when > 1 device; tap (only when > 1) toggles `open`.
- when `open`: one **Row** per device (all devices, including the current), `Layout.leftMargin: 8`, `current` =
  device.current; click → `picked(id)` and close the list.

### 3.1 Sound popout
`ColumnLayout` spacing 10. On creation calls `audio.refreshApps()` (the app list is read only on demand).
1. Header row (`RowLayout`, fillWidth, spacing 8): Header "Sound" (no subtitle) + Glyph `tune` 18 px, colour
   `textSecondary` → `accent` on hover, hand cursor; tap → `explorer.exe ms-settings:sound`.
2. Section:
   - Level "Volume": value `audio.volume`, muted `audio.muted`, glyph `volumeGlyph(...)`; moved → `setVolume(v)`;
     icon → `toggleMute()`.
   - DevicePicker for outputs: devices `audio.devices`, current `audio.deviceName`; picked → `setDevice(id)`.
   - divider (only if `microphone.available`): 1 px tall, fillWidth, colour `text@0.08`, top/bottom margins 4
     (inside the section's spacing of 6).
   - Level "Microphone" (only if available): glyph `mic_off` when muted else `mic`; moved → `microphone.setVolume`,
     icon → `microphone.toggleMute()`.
   - DevicePicker for inputs (only if available) → `microphone.setDevice(id)`.
3. Apps header (`RowLayout`, fillWidth, topMargin 2, spacing 4; visible when `audio.apps.length > 0`):
   Label "Apps · N" 11 px and Glyph expand_less/expand_more; both `textTertiary`, `text` while hovered; hand cursor;
   tap toggles `open` (initially false).
4. Apps Section (visible when open and apps non-empty): one **compact Level** per app:
   name = app name, value = app volume, muted = app muted, image = app icon (fallback glyph `music_note`).
   The row keeps its own value/muted locally (the backend does not re-send `apps` after a change): on move it sets
   its local value then `setAppVolume(key, value)`; icon toggles its local muted then `setAppMuted(key, muted)`.

### 3.2 Network popout
`ColumnLayout` spacing 10.
1. Header "Network", subtitle `primary.kind === "none" ? "Not connected" : (primary.ssid || primary.name)`.
2. `GridLayout` 2 columns, columnSpacing 14, rowSpacing 4, visible when kind ≠ "none". 8 Labels (max width 200),
   even indices (keys) `textTertiary`, odd (values) `text`:
   - "Type" → `wifi` ⇒ "Wi-Fi", `ethernet` ⇒ "Ethernet", otherwise the raw kind ("mobile"/"other").
   - "Internet" → online ⇒ "Connected"; connectivity `"local"` ⇒ "Local only"; else "Limited".
   - "Adapter" → `primary.adapter` (adapter friendly name).
   - "IP" → `primary.ipAddress` (first IPv4 unicast).
3. Wi-Fi row (only if `wifi.available`, i.e. a Wi-Fi radio exists): Label "Wi-Fi" (fillWidth) + Switch
   on = `wifi.enabled`; toggle → `wifi.setEnabled(!wifi.enabled)`.
4. SettingsLink page `network`.

There is **no** list of Wi-Fi networks to join in this popout.

### 3.3 Bluetooth popout
`ColumnLayout` spacing 10. Sets `bluetooth.watching = true` on creation and `false` on destruction (devices are only
enumerated while shown).
1. Row (fillWidth, **minimumWidth 260**): Header "Bluetooth", subtitle `!radioOn ? "Off" : connected.length ?
   connected.join(", ") : "No devices connected"`; Switch on = `radioOn`, enabled = `!busy`, toggle →
   `setRadio(!radioOn)`.
2. When radio on: one Row per device in `bluetooth.devices` (sorted: connected first, then by name):
   text = name, current = connected, detail = `pending === address ? "…" : battery >= 0 ? battery + "%" : ""`.
   Click: connected → `disconnectDevice(address)`; else if `canConnect` → `connectDevice(address)`; else nothing.
3. Error Label (when `error` non-empty), colour `critical`. The backend clears the error after a timeout
   (`ERROR_SHOWN_MS`, value not recoverable from the binary; a few seconds).
4. SettingsLink page `bluetooth`.

### 3.4 Battery popout
`ColumnLayout` spacing **6**.
1. Header "Battery", subtitle `"<percent>% · " + (charging ? "Charging" : pluggedIn ? "Plugged in" : "On battery")`.
2. Label `timeNatural` (only if non-empty), `textSecondary` (e.g. "2 hours", humanize `naturaldelta` wording).
3. Label "Health N%" (`round(health)`), `textTertiary`, only when health is known.
4. SettingsLink page `batterysaver`.

## 4. Interactions (complete)

| where | input | action |
|---|---|---|
| sound icon (bar) | hover | popout 3.1 beside it |
| sound icon | left click (tap) | `audio.toggleMute()` |
| sound icon | wheel / touchpad scroll | volume ± 2 per event (clamped 0..100) |
| network / bluetooth / battery icon | hover | their popout |
| network / bluetooth / battery icon | click | nothing |
| notifications bell | see FrameNotifications spec | |
| Level track | press / drag | set to `round(x/width*100)` |
| Level track | wheel | ± 2 per event |
| Level mute button | click | toggle mute (output, mic, or app session) |
| DevicePicker header | click (only if > 1 device) | expand/collapse the device list |
| device row | click | set Windows default device for that flow, collapse |
| "tune" glyph | click | `explorer.exe ms-settings:sound` |
| Apps header | click | expand/collapse the per-app section |
| Wi-Fi switch | click | turn the Wi-Fi radio on/off |
| Bluetooth switch | click (when not busy) | turn the Bluetooth radio on/off |
| Bluetooth device row | click | connect / disconnect (classic audio devices only can be (dis)connected) |
| "More settings" | click | `explorer.exe ms-settings:network` / `bluetooth` / `batterysaver` |

No right-click, keyboard or drag-and-drop handling in this widget (right-click on the bar opens the bar's
context menu, FrameMenu.qml). Settings are opened with `["explorer.exe", "ms-settings:" + page]`; natively
`ShellExecuteW(NULL, L"open", L"ms-settings:sound", …)`.

## 5. Data sources

### 5.1 Output audio — `AudioOutput` (YASB `core/services/volume`, pycaw/comtypes)
API: `available`, `deviceName`, `devices` [{id, name, current}], `volume` (int 0–100), `muted`, `apps`, signals
`volumeChanged`, `deviceChanged`, `appsChanged`; methods `setVolume(int)`, `setMuted(bool)`, `toggleMute()`,
`setDevice(id)`, `refreshApps()`, `setAppVolume(key,int)`, `setAppMuted(key,bool)`, `beep()`.
How YASB does it:
- default endpoint = `IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender, eMultimedia)`; device list =
  `EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)`; current = id equal to `GetDefaultAudioEndpoint(eRender, eConsole)`.
  Names from the property store `PKEY_Device_FriendlyName`, falling back to `PKEY_Device_DeviceDesc`, read alone
  (reading all properties costs ~35 ms per endpoint).
- volume = `round(IAudioEndpointVolume::GetMasterVolumeLevelScalar() * 100)`, muted = `GetMute()`; set via
  `SetMasterVolumeLevelScalar(v/100)` / `SetMute`.
- push updates: `IAudioEndpointVolume::RegisterControlChangeNotify` (→ `volumeChanged`) and
  `IMMDeviceEnumerator::RegisterEndpointNotificationCallback` (`OnDefaultDeviceChanged`, `OnDeviceStateChanged` →
  `deviceChanged`, then the volume interface is re-acquired and the apps refreshed). No polling.
- set default: `IPolicyConfig::SetDefaultEndpoint(id, role)` for each role (`eConsole`, `eMultimedia`,
  `eCommunications`).
- apps: `IAudioSessionManager2::GetSessionEnumerator` on the default render device; each `IAudioSessionControl2`
  with a process; excludes `taskhostw.exe`, `audiodg.exe`, `svchost.exe`, `shellhost.exe`,
  `shellexperiencehost.exe` (blacklist may be longer); sessions grouped by `GroupingParam` (one row per group);
  name = `DisplayName` unless empty or `ms-resource:` → process name without `.exe`, title-cased; icon from the
  process exe / AUMID; volume `ISimpleAudioVolume::GetMasterVolume` ×100, mute `GetMute`. `key` = index into the
  list read at the last `refreshApps()`; `setAppVolume(key, v)` → `SetMasterVolume(v/100)` on that session.
Rust: `windows` crate `Win32::Media::Audio` (`IMMDeviceEnumerator`, `IAudioEndpointVolume`,
`IAudioEndpointVolumeCallback` impl via `#[implement]`, `IMMNotificationClient`, `IAudioSessionManager2`,
`IAudioSessionControl2`, `ISimpleAudioVolume`). `IPolicyConfig` is undocumented: CLSID
`{870af99c-171d-4f9e-af0d-e63df40c2bc9}`, IID `{f8679f50-850a-41cf-9c72-430f290290c8}` (define the vtable by hand;
after IUnknown come GetMixFormat, GetDeviceFormat, ResetDeviceFormat, SetDeviceFormat, GetProcessingPeriod,
SetProcessingPeriod, GetShareMode, SetShareMode, GetPropertyValue, SetPropertyValue, **SetDefaultEndpoint**(LPCWSTR id,
ERole), SetEndpointVisibility). Callbacks arrive on an MTA thread — post a message to the
UI thread.

### 5.2 Input audio — `AudioInput`
Same as output with `eCapture` (`GetDefaultAudioEndpoint(eCapture, eConsole)`): `available`, `deviceName`, `devices`,
`volume`, `muted`, `setVolume`, `setMuted`, `toggleMute`, `setDevice`. No apps. (The compiled `setVolume` also
references `setMuted` — probably unmutes when a level is set; ambiguous, verify against YASB.)

### 5.3 Network — `NetworkConnections` + `WifiNetworks`
`network.primary` (QVariantMap) keys seen in the backend: `kind` (`wifi`/`ethernet`/`mobile`/`other`/`none`),
`name` (profile name), `ssid`, `signal` (bars), `adapter` (friendly name), `adapterId`, `ipAddress`, `connectivity`
(`none`/`local`/`constrained`/`internet`, from `NetworkConnectivityLevel`), `internet`, `constrained`, `metered`,
`mobileType`.
YASB: WinRT `Windows.Networking.Connectivity.NetworkInformation.GetInternetConnectionProfile()` (fallback: first
connected profile), re-read on `NetworkInformation.NetworkStatusChanged`, on a worker thread. kind: `IsWlanConnectionProfile`
→ wifi (SSID from `WlanConnectionProfileDetails.GetConnectedSsid()`), `IsWwanConnectionProfile` → mobile,
`NetworkAdapter.IanaInterfaceType` 6 → ethernet, otherwise other. IP + adapter name from
`GetAdaptersAddresses` matched by `InterfaceGuid` = `NetworkAdapter.NetworkAdapterId`. Signal changes come from
`WlanRegisterNotification` (MSM `SIGNAL_QUALITY_CHANGE`) — not used by this widget.
`WifiNetworks`: `available` = a Wi-Fi radio exists; `enabled` = its `RadioState::On`; `setEnabled(b)` =
`Windows.Devices.Radios.Radio.RequestAccessAsync()` then `radio.SetStateAsync(On/Off)` on the `RadioKind::WiFi`
radio (Windows may prompt the first time). Watches `Radio.StateChanged`.
Rust: `windows` crate `Networking::Connectivity`, `Devices::Radios`, `Win32::NetworkManagement::IpHelper`.

### 5.4 Bluetooth — presence probe + `BluetoothMonitor`
- `bluetoothPresent`: at startup runs once
  `powershell.exe -NoProfile -NonInteractive -Command "(Get-PnpDevice -Class Bluetooth -PresentOnly -ErrorAction
  SilentlyContinue | Measure-Object).Count"`, true when > 0. Never re-checked. Native: `BluetoothFindFirstRadio`
  succeeds, or `SetupDiGetClassDevsW(&GUID_DEVCLASS_BLUETOOTH, NULL, NULL, DIGCF_PRESENT)` has ≥ 1 entry.
- `BluetoothMonitor`: `radioOn`, `connected` (list of names), `devices` (model rows: `name`, `address`, `paired`,
  `remembered`, `known`, `connected`, `battery` (−1 unknown), `profiles`, `canConnect`, device type), `busy`,
  `pending` (address being (dis)connected), `error`, `watching`; methods `setRadio`, `connectDevice`,
  `disconnectDevice`, `refresh`, `scan`.
  YASB: radio via WinRT `Radio` (`RadioKind::Bluetooth`, `SetStateAsync`, `StateChanged`); classic devices via
  `BluetoothFindFirstDevice/NextDevice` (authenticated + remembered + connected), LE via
  `BluetoothLEDevice`/`DeviceInformation.FindAllAsync`; connection changes via `ConnectionStatusChanged` per
  device and an adapter `DeviceWatcher`; battery from PnP property `DEVPKEY_Bluetooth_Battery`
  (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid 2) read with `CM_Locate_DevNodeW` + `CM_Get_DevNode_PropertyW` on
  BTHENUM / BTHLE / BthHFEnum nodes containing the MAC (prefers BthHFEnum).
  Connect/disconnect works **only for classic audio devices** (`canConnect`): it finds the device's KS audio
  endpoints (by MAC / name / ContainerId through `IDeviceTopology`) and sends `KSPROPERTY_ONESHOT_RECONNECT` /
  `KSPROPERTY_ONESHOT_DISCONNECT` of `KSPROPSETID_BtAudio` (`{7FA06C40-B8F6-4C7E-8556-E8C33A12E54D}`) via
  `IKsControl::KsProperty`, then waits for the endpoint to become Active/Unplugged (timeout). Errors like
  "Failed to connect device. Is it powered on and in range?" / "Use Windows Settings to manage this device".
  Rust: same APIs (`Win32::Devices::Bluetooth`, `Devices::Bluetooth`, `Devices::Enumeration`,
  `Win32::Devices::DeviceAndDriverInstallation`, `Win32::Media::KernelStreaming`).

### 5.5 Battery — `BatteryMonitor`
`available`, `data` map keys: `percent`, `charging`, `pluggedIn`, `timeRemaining`, `timeUnlimited`, `timeUnknown`,
`timeText` (H:MM:SS), `timeNatural` (words, "" when no estimate), `voltage`, `capacity`, `fullCapacity`,
`designedCapacity`, `temperature`, `cycleCount`, `health`, `chemistry`; polled on a timer (`updateInterval`, default
not recoverable; a few seconds).
YASB: `GetSystemPowerStatus` (percent, AC line, `BatteryLifeTime`) + the battery device (`SetupDiGetClassDevs(
GUID_DEVCLASS_BATTERY)`, `IOCTL_BATTERY_QUERY_TAG`, `IOCTL_BATTERY_QUERY_INFORMATION`, `IOCTL_BATTERY_QUERY_STATUS`)
for charging state, capacities, `health = FullChargedCapacity / DesignedCapacity * 100`.
Rust: same; or `Windows.Devices.Power.Battery.AggregateBattery.GetReport()` plus `ReportUpdated` event.
`available` false on desktops (`BATTERY_FLAG_NO_BATTERY`).

## 6. Config / persisted state
None of its own. Reads only the theme. (`popoutParts` / `popout` are the contract with `frame.qml`.)

## 7. Edge cases and gotchas
- `volumeGlyph` never shows `volume_up` below 67 % (both middle branches return `volume_down`) — keep it.
- The wheel step is per wheel *event*, not per 120 units — high-resolution mice and touchpads change volume much
  faster than notched wheels. Faithful port: ±2 per `WM_MOUSEWHEEL` message regardless of delta.
- A Level's knob grows 14→16 on press and its x is computed from its own width, so the knob shifts by up to 2 px on
  press; there is no animation on the knob.
- Track height animates (120 ms) on hover, so hover-in/out must be tracked on the track area (24 px tall), not just
  the 6 px line.
- App rows keep local state; `audio.apps` is not re-sent after `setAppVolume`. `key` is an index from the last
  `refreshApps()` — if sessions change while open, keys may point at another session.
- The apps section and device lists start **closed** every time the popout is created.
- Volume changes made here also make FrameOsd flash (it listens to the same endpoint notifications).
- Bluetooth presence is decided once at startup by a PowerShell probe (≈ 1 s late); before it finishes the
  Bluetooth icon is hidden.
- With no adapter, `BluetoothMonitor` reports radio off; the icon is hidden by `bluetoothPresent`, not by
  `radioOn`.
- `accent == text` in this theme, so "connected" Bluetooth looks like "on"; charging battery looks normal.
- The network "Type" row shows raw strings "mobile"/"other" (not translated) for those kinds.
- `Process` used for settings: `settings.start()` launches without waiting; repeated clicks launch again.
