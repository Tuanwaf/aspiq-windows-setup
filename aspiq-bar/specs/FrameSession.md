# FrameSession — reimplementation spec

Sources: `~/.config/yasb/widgets/FrameSession/FrameSession.qml`, `layouts/FrameDrawer.qml` (drawer),
`widgets/FrameWelcome/ThemeSettings.qml`. Backend: `Yasb.PowerSession` (`core/services/power_menu/{session,
power_commands}.pyc`), `Yasb.Hotkey` (`core/utils/hotkey.pyc`, `core/utils/win32/hotkeys.pyc`).

---

## 1. Purpose and placement

Caelestia-style session menu: five big square buttons stacked vertically in a drawer that grows out of the
**right** border bar, opened with a global hotkey. Takes **no room** on the bar (`implicitWidth/Height 0`).

Bar `frame-right` (edge right, thickness 10), slot **center** (after `FrameOsd`). Drawer `align: "center"` →
vertically centred on the right bar.

## 2. Visual layout

Content: `ColumnLayout spacing 12` of 5 buttons, each **72 × 72** (`buttonSize`) → content 72 wide,
`5*72 + 4*12 = 408` tall.

| Index | glyph (ligature) | codepoint (verify; prefer ligature) | tooltip | action |
|---|---|---|---|---|
| 0 | `lock` | U+E899 (Symbols) / U+E897 (Icons) | Lock | `lock` |
| 1 | `logout` | U+E9BA | Sign out | `signout` |
| 2 | `downloading` | U+F001 | Hibernate | `hibernate` |
| 3 | `restart_alt` | U+F053 | Restart | `restart` |
| 4 | `power_settings_new` | U+E8AC | Shut down | `shutdown` |

Button visuals:
| State | Fill | Radius | Glyph colour |
|---|---|---|---|
| selected (`index === current`) | `accent` | **36** (= size/2, a circle) | `textOnAccent` |
| not selected | `card` (= `Qt.darker(background, 1.45)`, i.e. HSV value ÷ 1.45) | **18** | `text` |

- Glyph: Material Symbols Rounded, **26 px** (`iconFont.pixelSize 26`), weight default 400, centred.
- Animations: radius `NumberAnimation 250 ms` bezier `[0.2, 0, 0, 1]`; colour `ColorAnimation 150 ms` (linear).
  Glyph colour switches instantly.
- No separate hover state: hovering a button makes it the selected one.
- Tooltip: Qt Quick Controls `ToolTip` (style **FluentWinUI3**, so a WinUI3-looking tooltip) in its own popup window,
  shown while hovered after **600 ms** delay, text = name. Position = Qt default (above the button, centred).
  Native: a Win32 tooltip or a small own window; exact style is the FluentWinUI3 tooltip (system-theme coloured
  rounded box) — approximate.
- Pointing-hand cursor.

### Drawer (FrameDrawer.qml; general drawer specced separately — values used here)
- `padding 16`, `fillet 18`, `cornerRadius 24`, `panelColor = bar.color` (theme `background`), soft shadow
  (black, opacity 0.5, blur 0.8, blurMax 24).
- Panel size: length (along bar) `408 + 32 = 440`; depth (across) `72 + 32 = 104`.
- Window: along `ceil(440 + 2*18) = 476`, across `ceil(104 * 1.15) = 120`; x = right bar's left edge − 120,
  y = bar top + (barHeight − 476)/2, rounded. Outline: a panel with concave 18 px fillets into the bar and 24 px outer
  corners; it grows by `shownDepth = 104 * reveal`.
- Contents sit at the far side of the growing body (slide out with it), `opacity = contentsShown`.
- Open (pinned): `reveal` 0→1 in **450 ms** bezier `[0.38, 1.21, 0.22, 1]` (overshoots past 1), parallel
  `contentsShown` 0→1 in **220 ms** `[0.2, 0, 0, 1]`.
- Close: `reveal`→0 in **247.5 ms** (450×0.55) `[0.05, 0.7, 0.1, 1]`; `contentsShown`→0 in **132 ms** (220×0.6),
  same curve; then the window hides two frames later.

## 3. Open / close

- Hotkey `ThemeSettings.sessionHotkey` (default **`alt+w`**) → `current = 4` (Shut down pre-selected), then
  `drawer.toggle()`: if shown → close, else `open(true)` (pinned): window shown, raised, **activated**
  (`requestActivate`), keyboard focus on the ColumnLayout.
- Closes on: hotkey again, `Escape`, a click on any button (runs it), a press inside the drawer window but outside
  the panel body, or the drawer window losing activation (click elsewhere / Alt+Tab).
- Pinned drawers ignore pointer-leave (no hover-close). The drawer is never opened by hover.
- Widget destroyed → `drawer.hide()`.

## 4. Interactions

| Input | Effect |
|---|---|
| `alt+w` (global) | reset selection to Shut down, toggle drawer |
| Up | `current = max(0, current − 1)` |
| Down | `current = min(4, current + 1)` |
| Return / Enter (keypad) | run `current` |
| Escape | close |
| Hover a button | `current = that index` (sticky after leaving) |
| Click (tap) a button | run it |

`run(index)`: `drawer.close()` then **immediately** `PowerSession.run(action)` (the command doesn't wait for the
close animation).

PowerSession actions (from power_commands.pyc strings; flag order inferred):
| action | command |
|---|---|
| `lock` | `rundll32.exe user32.dll,LockWorkStation` |
| `signout` | `shutdown /l` |
| `hibernate` | `shutdown /h` |
| `restart` | `shutdown /r /t 0` |
| `shutdown` | `shutdown /s /hybrid /t 0` (hybrid = Fast Startup shutdown) |
| (others, for FramePowerMenu) `sleep` | `SetSuspendState(FALSE, FALSE, FALSE)` from powrprof after enabling `SeShutdownPrivilege` (`OpenProcessToken`/`AdjustTokenPrivileges`); string `rundll32 powrprof.dll,SetSuspendState Sleep` also present |
| `force_restart` | `shutdown /r /f /t 0` |
| `force_shutdown` | `shutdown /s /f /t 0` |

YASB's `_connect_about_to_quit` + `exit_application` suggest that for sign-out/restart/shutdown YASB **quits itself
first and runs the command from its about-to-quit handler** (`Popen(..., CREATE_NO_WINDOW)`). Native: flush any
state, then `CreateProcessW` with `CREATE_NO_WINDOW` (or call `ExitWindowsEx`/`InitiateShutdownW` directly).

## 5. Data sources

None live. Hotkey: YASB parses `"alt+w"` → `RegisterHotKey(NULL/thread, id, MOD_ALT (| MOD_NOREPEAT), 'W')` on a
background thread with a message loop, dispatching `WM_HOTKEY` to the widgets of the target screen (Hotkey `screen`
unset → default follow behaviour; here only the primary screen has bars). Native: `RegisterHotKey` on the bar's UI
thread with `MOD_ALT | MOD_NOREPEAT`, VK `0x57`. Key-name table in hotkeys.pyc supports `win/super/meta, ctrl/control,
alt, shift` + one key (letters, digits, F-keys, `space, enter, escape, …`).

## 6. Config / persisted settings

- `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` key `"sessionHotkey"` (string,
  `""` = none, default `"alt+w"`). Read only by this widget.
- Hardcoded: `buttonSize 72`, `buttons` list above, colours `card/accent/text/textOnAccent`, icon font 26 px.

## 7. Edge cases / gotchas

- `alt+w` must not collide with whkd (comment: Alt+U belongs to whkd). If `RegisterHotKey` fails, log it.
- Selection resets to the last button on every hotkey open, but not on keyboard/hover changes.
- The drawer must take keyboard focus (foreground activation) when opened from a hotkey; `SetForegroundWindow` from a
  `WM_HOTKEY` handler is permitted because the hotkey grants foreground rights.
- Hibernate may be disabled (`powercfg /h off`) → `shutdown /h` fails silently.
- Hover sets `current`; a mouse resting over a button while using arrows will re-select on the next mouse move only.
- Contents opacity vs reveal overshoot: the body width briefly exceeds 104 (up to ~1.15×); the window is 120 wide to
  allow it.
