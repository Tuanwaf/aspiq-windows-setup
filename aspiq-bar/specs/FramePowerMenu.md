# FramePowerMenu — reimplementation spec

Sources: `~/.config/yasb/widgets/FramePowerMenu/FramePowerMenu.qml`; YASB `Yasb.PowerSession`
(`core/services/power_menu/{session,power_commands}.pyc`), `Yasb.Common.PopupWindow`, `Yasb.Backdrop`,
YASB's stock `Yasb/Widgets/PowerMenu/PowerMenu.qml` (for the intended user-info source `Yasb.User`).

---

## 1. Purpose and placement

A power glyph on the bar; clicking it opens a **full-screen "solar system" overlay**: the user block is the sun at
screen centre and each action button is a planet orbiting it on its own ellipse.

Bar `frame-left` (left edge, 48 px), slot **bottom**, third: `FrameSystray, FrameStatus, FramePowerMenu, FrameClock`
(14 px spacing, padding 12).

## 2. On the bar

- Item implicit size `iconSize × iconSize` = **16 × 16** (`theme.bar.iconFont.pixelSize` 16); the slot stretches its
  width to **24**, height 16. Glyph centred.
- Glyph `power_settings_new` (U+E8AC; prefer ligature), font "Material Symbols Rounded" **16 px**, weight **400**,
  colour `text`.
- No hover/press visuals. Whole 24×16 item is clickable, pointing-hand cursor. Left click (MouseArea `onClicked`,
  left button only) → `open()`.

## 3. The overlay

### Window
- Created on open (only one at a time; `opened` guard). Covers the **widget's screen**: x/y/w/h =
  `screen.virtualX, virtualY, width, height` (logical px; full monitor incl. bars/taskbar).
- Flags: `Tool | Frameless | StaysOnTop`, transparent. On open: `power.refresh()` (uptime), show,
  **activate** (`requestActivate`), start fade-in. Focus scope has focus; first planet (index 0) holds focus.
- **Backdrop blur**: `Backdrop { bar: …, item: shade }` blurs only if the bar config has `backdrop`; the frame bars
  have none → **no blur**, plain dim.

### Layers (back to front)
1. **Shade**: full window, `#000000` @ alpha **0.60** (`dim`), item opacity = `reveal`.
2. Full-window click catcher: any click not on a planet → `dismiss("")`.
3. **System** item at screen centre (1×1 origin), `opacity = reveal`,
   `scale = fit × (0.86 + 0.14 × reveal)` (scale origin = the centre point).

`reveal` 0→1: **200 ms** bezier `[0.2, 0, 0, 1]` on open. Dismiss: `reveal`→0 **200 ms** bezier
`[0.3, 0, 0.8, 0.15]` (accelerating), then the window closes and, if an action was chosen, `PowerSession.run(action)`.

### Geometry
- `count = 5` buttons, `withUser = true`.
- Orbit half-axes: `orbitX(i) = 300 + i*105`, `orbitY(i) = 175 + i*62` → i=0: 300×175, 1: 405×237, 2: 510×299,
  3: 615×361, 4: 720×423. (Without user: `150 + i*95`, `95 + i*58`.)
- `fit = min(1, W*0.92 / (2*(orbitX(4) + 60)), H*0.92 / (2*(orbitY(4) + 80)))` = `min(1, W*0.92/1560, H*0.92/1006)`
  — at 1920×1080 logical: `min(1, 1.132, 0.988) = 0.988`.
- **Rings** (`orbitRings true`): one ellipse per button centred at origin, radii `max(0.1, reveal*orbitX(i))` ×
  `max(0.1, reveal*orbitY(i))`, no fill, stroke **1 px** (scaled with the system item), colour `#ffffff` @ **0.08**.
  They grow out of the sun with `reveal`. Drawn behind sun and planets (z 0, declared first).

### The sun (user block), centred at origin, `Column spacing 6`
(Column centre is at the origin; total height determines vertical offset.)
1. **Avatar** 96×96 (`avatarSize`):
   - if picture loaded: image `PreserveAspectCrop`, decoded at 192×192, masked to a circle;
   - else: circle fill `#ffffff` @ 0.1, 1 px border `#ffffff` @ 0.2, glyph `person` (U+E7FD) popup icon font
     **38 px** (`round(96*0.4)`), white.
2. Spacer 8 px (plus the column's 6 px spacing on both sides → 20 px between avatar and name).
3. **Name**: `Rubik 32 px weight 600`, white, centred.
4. Email (`Rubik 13 / 600`, white @ 0.7) — **`visible: false`, never shown** (Column skips it).
5. **Account-type pill**: width `labelWidth + 16`, height `labelHeight + 6`, radius = height/2, fill white @ 0.12;
   label `Rubik 11 / 600`, white @ 0.85.

**IMPORTANT — current behaviour is broken in YASB**: the widget reads `power.avatar`, `power.userName`,
`power.email`, `power.accountType`, but YASB 3.0's `PowerSession` exposes only `uptime`, `refresh()`, `run()`.
`yasb.log` shows `FramePowerMenu.qml:388 Unable to assign [undefined] to QUrl`, `:412`, `:421`, `:437 … to QString`
on every load. So today the overlay shows: the **placeholder person circle**, an **empty name line** (still takes the
line height of a 32 px Rubik line), and a **tiny empty pill** (16 px wide × (11 px line height + 6) tall, white @ 0.12).
Decide: replicate pixel-exact (empty), or implement the intended data via YASB's `Yasb.User` equivalents (below).
Recommended: implement real data — it's what the design intends and the stock PowerMenu does.

Intended data (`core/services/user/account.pyc`):
- name: `GetUserNameExW(NameDisplay)`, fallback `GetUserNameW`.
- accountType: `"Administrator"` if the token groups contain `S-1-5-32-544`, else `"Standard User"`
  (`OpenProcessToken(TOKEN_QUERY)` + `GetTokenInformation(TokenGroups)`; note under UAC the group is present but
  deny-only — YASB just checks membership).
- picture: registry `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\<SID>` values `Image32`,
  `Image48`, …, `Image1080` → pick the largest existing file; fallback
  `%ProgramData%\Microsoft\User Account Pictures\user-192.png`.
- email: enumerate `HKCU\Software\Microsoft\IdentityCRL\UserExtendedProperties` subkeys (key name = email) — unused
  since hidden.

### The planets (buttons)
Buttons (`settings.buttons`), index 0 innermost:
| i | action | label | glyph (popupIcons) |
|---|---|---|---|
| 0 | lock | Lock | `lock` |
| 1 | signout | Sign out | `logout` (U+E9BA) |
| 2 | sleep | Sleep | `bedtime` (U+EF44) |
| 3 | restart | Restart | `restart_alt` (U+F053) |
| 4 | shutdown | Shut down | `power_settings_new` (U+E8AC) |

Per planet `i` (item 88 × 100, children: disc 88×88 at top, label below):
- `angle = i*2.399 + orbitTime * 2π / (30 * (1 + 0.35 i)^1.5)` (`orbitPeriod 30` s for i=0; periods ≈ 30, 47.2,
  65.8, 86.0, 107.4 s). Angle measured from +x, y down (screen coords): `depth = sin(angle)`, +1 = bottom (near).
- Position (top-left, relative to origin): `x = -44 + reveal*orbitX(i)*cos(angle)`,
  `y = -44 + reveal*orbitY(i)*depth` → the **disc centre** lies on the ellipse; planets fly out from the sun as
  `reveal` grows.
- `z = depth` (−1…1): planets with depth < 0 (upper half) render **behind the sun block and rings** (z 0);
  depth > 0 in front.
- `nearness = (depth + 1)/2`; `scale = 0.85 + 0.2*nearness` (0.85…1.05), `opacity = 0.8 + 0.2*nearness`.
  Scale origin = item centre (44, 50), not the disc centre.
- Disc: circle 88 (radius 44), fill `accent` @ **0.90** pressed / **0.70** hovered or keyboard-focused /
  **0.50** otherwise; border **2 px** white @ **0.28** when keyboard-focused, else **1 px** white @ **0.014**.
  No colour animation (instant).
- Glyph: popup icon font (Material Symbols Rounded, weight 400) **24 px**, white, centred in disc.
- Label: `Rubik 13 / 600`, white, centred, top = disc bottom + **10**.
- Hit area = the whole 88×100 rectangle (not just the disc).

### Orbit time
- `orbitTime += frameTime * timeScale` every frame while visible.
- `holds` = number of planets hovered + number keyboard-focused (`visualFocus`).
  `timeScale` target = 0 if `holds > 0` else 1, animated **250 ms** bezier `[0.2, 0, 0, 1]` → orbits ease to a stop
  under the pointer/focus and ease back.
- `visualFocus` is only true for keyboard-driven focus (Tab/Backtab/arrow), so the initially focused planet 0 is not
  highlighted and doesn't stop time.

### Uptime
`showUptime: false` → hidden. (If enabled: bottom-centre, 48 px above bottom, `Rubik 12`, white @ 0.7,
opacity = reveal, text `"Up D d H h"` / `"Up H h M min"` / `"Up M min"` from `GetTickCount64()/1000`.)

## 4. Interactions

| Input | Effect |
|---|---|
| Click bar glyph | open overlay (ignored if already open) |
| Click planet | `dismiss(action)` → fade out 200 ms → close → run action |
| Click elsewhere | `dismiss("")` |
| Escape | `dismiss("")` |
| Overlay loses activation | `dismiss("")` |
| Right / Left arrow | focus next / previous planet in focus chain (Tab / Backtab reason → visual focus) |
| Tab / Shift+Tab | same (Qt default focus chain; T.AbstractButton focusPolicy StrongFocus) |
| Return / Enter | click focused planet |
| Space | click focused planet (AbstractButton default) |
| Hover planet | highlight (0.70), orbits ease to stop |

`dismiss` is ignored while a fade-out is already running.

Actions (PowerSession.run; see FrameSession.md for full table): `lock` → `rundll32.exe user32.dll,LockWorkStation`;
`signout` → `shutdown /l`; `sleep` → `SetSuspendState(FALSE, FALSE, FALSE)` with `SeShutdownPrivilege` enabled;
`restart` → `shutdown /r /t 0`; `shutdown` → `shutdown /s /hybrid /t 0`. Others supported by the settings:
`hibernate` (`shutdown /h`), `force_restart` (`/r /f /t 0`), `force_shutdown` (`/s /f /t 0`) — their glyphs
(`popupIcons.hibernate/forceRestart/forceShutdown`) are **unset** (empty) in this widget.

## 5. Data sources

- Uptime only (`GetTickCount64`), refreshed at open. (User info: see section 3.)
- Native Rust: `GetTickCount64`; user info via `GetUserNameExW`, `CheckTokenMembership`/`GetTokenInformation`,
  registry `RegGetValueW` for AccountPicture; load avatar with WIC → D2D bitmap, draw with an ellipse geometry
  mask (`ID2D1Factory::CreateEllipseGeometry` + `FillGeometry` with a bitmap brush, or a layer with geometric mask).
- Rendering: a full-screen layered/DirectComposition window (`WS_EX_TOPMOST | WS_EX_TOOLWINDOW`, premultiplied
  alpha), driven by a per-frame timer/`DCompositionWaitForCompositorClock`; sort planets by `depth` relative to the
  sun (draw rings, planets with depth<0, sun, planets with depth≥0 — ties at 0 follow declaration order: planets
  after sun).

## 6. Config / persisted settings

None read from files. Hardcoded settings: `icon "power_settings_new"`, `iconSize 16`, buttons as above,
`showUser true`, `avatarSize 96`, `showUptime false`, `orbitPeriod 30`, `orbitRings true`, `orbitDepth true`,
`dim 0.60`, `animationDuration 200`, `textColor = text`, `menuColor #ffffff`, fonts: userName Rubik 32/600,
email 13/600, accountType 11/600, button 13/600, uptime 12, buttonIconSize 24.

## 7. Edge cases / gotchas

- The overlay is a separate top-most window; it must get foreground activation (we're handling a click in our own
  window, so `SetForegroundWindow` is allowed) or the deactivate-dismiss fires immediately / keys don't arrive.
- `fit` is computed from the window's logical size; ring stroke and all sizes scale with `fit*(0.86+0.14·reveal)`.
- Depth-sorting relative to the sun is a visible feature (planets pass behind the name).
- Orbits continue while the mouse rests anywhere except on a planet; with keyboard focus on a planet they stop.
- The action runs **after** the 200 ms fade-out (unlike FrameSession, which runs immediately).
- Open again right after close works because `opened` is cleared when the window becomes invisible.
- User-info fields are currently empty in YASB (bug) — see section 3.
