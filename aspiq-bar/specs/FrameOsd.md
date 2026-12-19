# FrameOsd — reimplementation spec

Source: `~/.config/yasb/widgets/FrameOsd/FrameOsd.qml` (187 lines), its drawer `layouts/FrameDrawer.qml`, and the
YASB backends `AudioOutput` and `DisplayBrightness` (from `core/qmltypes/Yasb/plugins.qmltypes` and the compiled
`core/services/volume`, `core/services/brightness`).

## 1. Purpose and placement

Caelestia's OSD: **volume and brightness as two tall vertical sliders** in a drawer that grows out of the **right
border bar** (`frame-right`, `edge: right`, thickness 10). Widget list of that bar: top `FrameToasts`, **center
`FrameOsd`, `FrameSession`**, bottom `FrameUtilities`.

It shows:
- while the pointer rests on a **200 px** stretch in the middle of the right bar (the widget's own box), and
- for **1500 ms** after the default output's volume or mute changes (from anywhere: keys, FrameStatus, other apps),
  on the main screen only.

The widget draws **nothing** on the bar: it only takes `implicitWidth = bar.width` (10) and
`implicitHeight = hoverLength` (200) so the bar gives it a hover box ("the bar hides widgets with no size").

## 2. Properties

| property | value |
|---|---|
| hoverLength | 200 (px of bar) |
| flashDuration | 1500 (ms) |
| sliderWidth | 40 |
| sliderLength | 180 |
| trackColor | `card` |
| fillColor | `accent` |
| iconColor | `textOnAccent` |
| mutedColor | `textTertiary` |
| iconFont | `theme.popup.iconFont.family` = **Material Symbols Rounded**, pixelSize **16** (weight 400) |
| primary | `Qt.application.screens[0].name === bar.screenName` (first screen in Qt's list) |

Theme tokens (`themes/matugen.qml`, see `src/theme.rs`): `bg = hsl(H,S,min(L, S<0.08?0.21:0.26))` of the wallpaper
seed, `tint = hsl(H, S*0.55, 0.9)`; `accent = text = tint`, `textOnAccent = bg`, `textTertiary = tint@0.58`,
`card = darker(bg, 1.45)` (RGB/1.45). Drawer `panelColor = bar.color = background = bg`.

Glyphs: `volume_up` U+E050, `volume_off` U+E04F, `brightness_6` U+E3AB.

## 3. The drawer (FrameDrawer) as used here

`FrameDrawer { bar: osd.bar; keepOpen: zoneHover.hovered; title: "Frame OSD" }` with defaults:
`align: "center"`, `endMargin 40`, `fillet 18`, `cornerRadius 24`, `padding 16`, `spatialDuration 450`,
`spatialCurve [0.38, 1.21, 0.22, 1]` (overshoot), `fadeDuration 220`, `closeDelay 80`, `hoverMargin 16`,
`barHoldsOpen true`, `panelColor = bar.color`.

Geometry for the right edge (`vertical`, grows leftwards):
- content = the RowLayout below: `contentAlong` = 180 (height), `contentAcross` = 40 + 12 + 40 = **92** (or 40 when
  brightness is unavailable, or 40 when audio is unavailable, 0 when both are).
- `targetDepth = contentAcross + 2*padding` = **124**; `length = contentAlong + 2*padding` = **212**.
- Window: `width = ceil(targetDepth * 1.15)` = 143, `height = ceil(length + 2*fillet)` = 248;
  `x = bar.left − width`; `y = bar.top + (bar.height − height)/2` — **centred on the whole right bar**, not on the
  OSD's hover stretch (align "center").
- Window flags: tool, frameless, topmost, no shadow, `WindowDoesNotAcceptFocus` (hover-opened = never pinned here),
  transparent.
- Shape: a filled path in `panelColor` with an outward fillet (radius 18) into the bar at each end and 24 px outer
  corners, depth = `shownDepth = targetDepth * reveal` (outline formula in FrameDrawer.qml `outline()`), with a drop
  shadow (`MultiEffect`: black, opacity 0.5, blur 0.8, blurMax 24).
- The contents sit at the far (left) side of the growing body, clipped to it, so they slide out of the bar; content
  opacity = `contentsShown`.
- Open animation: `reveal` 0→1 in 450 ms bezier (0.38, 1.21, 0.22, 1) ∥ `contentsShown` 0→1 in 220 ms bezier
  (0.2, 0, 0, 1). Close: `reveal`→0 in 247.5 ms (450*0.55) and `contentsShown`→0 in 132 ms (220*0.6), both bezier
  (0.05, 0.7, 0.1, 1); then two more frames are drawn empty before hiding (avoids Windows showing a stale frame).
  Once closing starts it finishes; the pointer coming back does not regrow it.
- Hover on panel: true while the pointer is within the panel's full-size rectangle + 16 px (`onPanel`), even while
  it is still growing. Leaving → `release()` → after `closeDelay` 80 ms closes unless `keepOpen`, pointer on panel,
  or `barHolds` (pointer on the bar within the panel's along-extent ±16 px and this drawer was the bar's
  `lastOpened`).
- A press on the window outside the body closes it.

## 4. Slider (the only visual)

`RowLayout { spacing: 12 }` of two Sliders, volume first (left), then brightness.

Slider = `Rectangle` 40 x 180, radius 20 (width/2), colour `card` (track).
- Fill: anchored to the bottom, full width, height `max(width, height * value/100)` = `max(40, 1.8*value)`,
  radius 20, colour `dimmed ? textTertiary : accent`. So at 0 % a 40x40 circle remains.
  `Behavior on height`: 150 ms, bezier (0.2, 0, 0, 1) — **disabled while dragging** (follows the pointer directly).
- Icon: glyph text, horizontally centred, anchored to the bottom with `bottomMargin = (40 − textHeight)/2`, i.e.
  vertically centred in the bottom 40x40 square; colour `textOnAccent` always (also when dimmed); 16 px.
- Input (`MouseArea`, fills the slider, hand cursor, no hover tracking):
  - press: value = `round(clamp(1 − y/height, 0, 1) * 100)` → `moved(value)`.
  - move while pressed: same.
  - wheel: `value ± 2` per wheel event (sign of `angleDelta.y`), clamped 0..100.
- Icon `TapHandler`: tap → `iconClicked()`.

Volume slider: value `audio.volume`, glyph `muted ? volume_off : volume_up`, dimmed = `audio.muted`,
visible = `audio.available`; moved → `audio.setVolume(v)`; icon → `audio.toggleMute()`.
Brightness slider: value `max(0, brightness.brightness)`, glyph `brightness_6`, never dimmed, visible =
`brightness.available`; moved → `brightness.setBrightness(v)`. No icon action.

No labels or percentages are shown.

## 5. Open / close logic

- `HoverHandler` on the widget's 10x200 box: when hovered becomes true → `drawer.open(false)`; `keepOpen` = hovered,
  so leaving the box releases it (close 80 ms later unless the pointer is on the panel / bar beside it).
- `settled`: false until a 2000 ms single-shot timer started at load fires — the first readings are not changes.
- `flash()`, on `audio.volumeChanged` or `audio.mutedChanged`: returns if not settled or not primary; else
  `drawer.open(false)` and restart `flashTimer` (1500 ms). When it fires → `drawer.release()` → the 80 ms close
  timer → close unless hovered/held.
- Changes made by dragging the OSD itself also call `flash()` (it is already open; the timer just restarts).
- `Component.onDestruction` → `drawer.hide()`.
- No click on the bar, no hotkey, no keyboard handling (the drawer is never pinned, so Escape does nothing).

## 6. Data sources

### Volume — `AudioOutput`
Default render endpoint volume 0–100 and mute, with change notifications. YASB: pycaw,
`IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender, eMultimedia)` → `IAudioEndpointVolume`,
`GetMasterVolumeLevelScalar`×100 rounded, `GetMute`; set with `SetMasterVolumeLevelScalar`/`SetMute`;
`RegisterControlChangeNotify` (IAudioEndpointVolumeCallback::OnNotify) pushes `volumeChanged`; an
`IMMNotificationClient` re-binds on default-device change.
Rust: `windows::Win32::Media::Audio::{IMMDeviceEnumerator, Endpoints::IAudioEndpointVolume,
Endpoints::IAudioEndpointVolumeCallback}`; implement the callback with `#[implement]`, post `WM_APP` to the UI
thread, compare with the last known (volume, muted) and flash on any difference. Keep the `IAudioEndpointVolume`
alive while registered.

### Brightness — `DisplayBrightness { window: osd.Window.window; pollInterval: 0 }`
API: `brightness` (int, −1 unknown), `available`, `monitor`, `displays`, `setBrightness(int)`, `refresh()`.
It controls **the monitor the bar's window is on** (`MonitorFromRect` of the window's screen geometry; follows
`screenChanged`). `pollInterval: 0` = external monitors are read only at start (no DDC polling).
YASB `BrightnessService`:
- monitors via `EnumDisplayMonitors`; each classified once (in parallel threads) as
  - **DDC/CI**: `GetNumberOfPhysicalMonitorsFromHMONITOR` + `GetPhysicalMonitorsFromHMONITOR` (dxva2),
    `GetVCPFeatureAndVCPFeatureReply(hPhysical, 0x10)` (VCP brightness; contrast 0x12) with retries
    (`DDC_ATTEMPTS`, `DDC_RETRY_SLEEP`), value scaled `current*100/maximum`; written with `SetVCPFeature(0x10,
    v*max/100)` from a background writer that keeps only the newest value per monitor (coalesces drags).
    `DestroyPhysicalMonitors` afterwards.
  - **internal panel** ("scheme"): the power scheme's display brightness — `PowerReadACValueIndex/DCValueIndex`
    and `PowerWriteACValueIndex/DCValueIndex` on `GUID_VIDEO_SUBGROUP` / `VIDEONORMALLEVEL` of the active scheme,
    then `PowerSetActiveScheme`; external changes (brightness keys) arrive through
    `RegisterPowerSettingNotification(GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS)` on a message-only window
    (`WM_POWERBROADCAST` / `PBT_POWERSETTINGCHANGE`). Only one internal panel owns the scheme value.
  - Metadata via `EnumDisplayDevices(EDD_GET_DEVICE_INTERFACE_NAME)` + WinRT `DisplayMonitor.FromInterfaceIdAsync`
    (connection kind INTERNAL).
- `available` = the window's monitor supports DDC or scheme brightness.
Rust: `windows::Win32::Devices::Display::{GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply,
SetVCPFeature, DestroyPhysicalMonitors}`, `Win32::System::Power::{PowerGetActiveScheme, PowerReadACValueIndex,
PowerWriteACValueIndex, PowerWriteDCValueIndex, PowerSetActiveScheme, RegisterPowerSettingNotification}`. Alternative
for laptops: WMI `root\WMI` `WmiMonitorBrightness` / `WmiMonitorBrightnessMethods.WmiSetBrightness`.
DDC I/O is slow (tens to hundreds of ms per call) — never on the UI thread; coalesce writes during drags.

## 7. Config / persisted settings
None. (Brightness itself persists in the monitor / power scheme.)

## 8. Edge cases and gotchas
- The drawer centres on the **whole** right bar while the hover zone is the OSD's 200 px box in the centre slot
  shared with FrameSession; with that slot's layout the zone may not be exactly centred (layout engineer: check the
  center slot's stacking; FrameSession is probably zero-size).
- The drawer is 124 px deep and 212 px long; the hover zone (200) is shorter than the panel, so `barHolds` (pointer
  on the bar alongside the panel ±16 px) is what keeps it open while moving along the bar.
- Clicking the volume icon: the icon's TapHandler and the slider's MouseArea both see the press (pointer handlers
  take a passive grab; the MouseArea below accepts the press), so in YASB a click on the icon very likely **also
  sets the volume to ~11 %** (y ≈ 160 of 180) before toggling mute. Verify on the real YASB; a port should probably
  make the bottom 40x40 icon area toggle mute only, or match whatever YASB visibly does.
- Brightness never flashes the OSD (only audio does); brightness keys show nothing.
- Volume changes caused by switching the default device may emit `volumeChanged` and flash the OSD (YASB re-reads
  the volume on device change). Ambiguous; a port flashing only on real (volume, muted) differences is close enough.
- `primary` uses Qt's first screen, which is normally the Windows primary monitor; the config only creates the
  frame on `primary` anyway.
- The first 2000 ms after start never flash.
- Mute shows the fill in `textTertiary` while the icon stays `textOnAccent` (low contrast is intended).
- When a slider is hidden (`visible: false`) the RowLayout shrinks; the drawer re-places itself when its length/depth
  changes (`onLengthChanged`/`onTargetDepthChanged` → `place()`).
