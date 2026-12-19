# FrameSystray — reimplementation spec

Sources: `~/.config/yasb/widgets/FrameSystray/FrameSystray.qml`, `layouts/Popout.qml`, `layouts/frame.qml`.
YASB backend: `Yasb.SystrayModel` (Python `core/services/systray/{model,systray,systray_hook,systray_monitor,utils}.py`
in `lib/library.zip`, only string dumps available) + `lib/YASBTrayHook.dll` (native, v1.0.2.0, MIT, amnweb/yasb).
Backend behaviour below is reconstructed from those strings; marked "inferred" where not certain.

---

## 1. Purpose and placement

The notification area. **Pinned** icons sit on the bar; all other (unpinned) icons show in the bar's shared hover
panel (Popout.qml). Clicks are forwarded to the owning app like the Windows tray. Icons can be pinned/unpinned
(pin badge in panel, Ctrl+click, or drag between bar and panel) and reordered by drag; order is persisted.

Bar `frame-left` (left edge, 48 px, vertical). Slot **bottom** (bottom-aligned), first of
`FrameSystray, FrameStatus, FramePowerMenu, FrameClock`; 14 px between widgets, bar padding 12.

## 2. Visual layout on the bar

Widget item: Loader width 24 (48 − 2×12); `implicitHeight = group.implicitHeight + 8` (vertical bar) → **4 px of
empty space above and below** the group, which is `anchors.centerIn`.

`group` = GridLayout, single column (vertical bar: `columns 1, rows 1000, flow TopToBottom`),
`rowSpacing = columnSpacing = iconSpacing` **8**, children centred (`Layout.alignment AlignCenter`):

1. One `TrayIcon` per pinned icon, in saved order. On the bar `padding 0` → cell **18 × 18**.
2. A **chevron** glyph, only if there are unpinned icons (`unpinnedIcons.count > 0`):
   text `chevron_right` for a left bar (`chevron_left` right bar, `expand_less` bottom bar, `expand_more` top bar),
   colour `text`, font = bar iconFont: "Material Symbols Rounded", **16 px**, weight **400**. (Codepoints:
   chevron_right U+E5CC, chevron_left U+E5CB, expand_less U+E5CE, expand_more U+E5CF; prefer ligature rendering.)
   The glyph's box is the font's line box for 16 px (≈16 wide; height = font ascent+descent, not 16 — measure it).

If no pinned icons and no unpinned icons: group is empty → widget height 8 (still takes a slot + spacing).

### TrayIcon cell (shared by bar and panel)
| Property | Value |
|---|---|
| Size | `iconSize + 2*padding` = **18** on bar, **34** in panel (`popoutCellPadding 8`) |
| Hover background | full-cell Rectangle, `radius 8` (`hoverRadius`), colour `hover` token (= `text` @ **0.1**), shown while hovered and no drag in progress |
| Icon | 18×18, centred, image rendered from `sourceSize 36×36` (2× for HiDPI), `PreserveAspectFit`, smooth |
| Pin badge (panel only) | 16×16 circle (radius 8) anchored to the cell's **top-right** corner, colour `accent`; glyph `keep` (U+E6AA) Material Symbols **12 px**, colour `textOnAccent`; visible only while that cell is hovered, in the panel, no drag in progress |
| While dragged | source cell opacity **0.3** |
| Cursor | pointing hand |

No hover/press animations (instant).

## 3. The panel (popout)

The whole systray item is a popout widget (`property Component popout`), so hovering **anywhere** on it — pinned
icons, the chevron, the 4 px margins — opens the shared Popout panel centred on the widget along the bar. Shared panel
behaviour (specced in Popout.md): opens immediately on hover, padding 16, fillet 18, corner radius 24, fill = bar
colour, enter `reveal` 500 ms bezier `[0.38, 1.21, 0.22, 1]`, content fade-in 300 ms `[0.34, 0.88, 0.34, 1]`,
fade-out 200 ms `[0.34, 0.8, 0.34, 1]`, closes 80 ms after the pointer leaves widget/panel/bar-span (16 px hover
margin), press outside the panel closes it, panel window non-activating.

**Held open:** the widget exposes `keepOpen = tray.menuOpen || dragging` — the panel does not close while an app's
tray context menu (opened from a click) is showing, nor during a drag. When `keepOpen` goes false the normal close
logic runs again.

Panel content: an Item sized to `panelColumn`, with a DropArea over the whole content.
`panelColumn` = ColumnLayout, **spacing 8**:

1. **Grid of unpinned icons** (visible if any): `columns 5` (`popoutColumns`), row/column spacing **0**, each cell a
   TrayIcon with padding 8 → **34×34** cells (icons 18 px, hover bg 34×34 radius 8, pin badge). Row-major order.
   Grid width = `min(count,5) × 34`, height = `ceil(count/5) × 34`.
2. **Empty text** (visible if no unpinned icons): `"No hidden icons"`, or `"Drop here to hide it"` while a drag is
   in progress; Rubik **12 px**, colour `textTertiary` (= `text` @ **0.58**).
3. **Tip line** (visible if any unpinned icons): width = grid width, height = text height, **clipped**. Text =
   tooltip of the icon under the pointer (`hoverTip`, set from bar icons too), else
   `"Pin an icon with its pin or by dragging it to the bar; Ctrl+click it there to unpin"`; Rubik **10 px**,
   `textTertiary`. If the text is wider than the line (`overflow = textWidth − lineWidth > 0`) it marquee-scrolls,
   looping forever: pause **1200 ms** → x to `−overflow` over `overflow × 33` ms (linear, ≈30 px/s) → pause
   **1200 ms** → back to 0 over `overflow × 33` ms. On every text change x resets to 0 and the loop restarts.

Panel depth = content width + 32; e.g. 7 hidden icons → 170 + 32 = 202 px deep, length 68 + 8 + ~12 + 32.

## 4. Interactions

| Input | Where | Effect |
|---|---|---|
| Hover | anywhere on widget | opens panel; hovering an icon sets `hoverTip` (cleared when leaving if unchanged) |
| Left click | icon (bar or panel) | `tray.click(iconId, Left)` → app gets its left-click/`NIN_SELECT` |
| Right click | icon | `tray.click(iconId, Right)` → app's context menu (`WM_CONTEXTMENU`) |
| Middle click | icon | `tray.click(iconId, Middle)` |
| Left click on pin badge | panel icon | `tray.togglePinned(iconId)` (pins it to the bar, appended at end) |
| Ctrl + left click | icon anywhere | `togglePinned` (bar → unpin to panel; panel → pin) |
| Left drag | icon | OS drag (`Drag.Automatic`, MoveAction, mime `application/x-yasb-systray-icon` = iconId as string, drag image = icon 18×18, hotspot 9,9) |
| Drop | bar group (DropArea = group rect grown by **4 px** each side) | `moveIcon(id, pinned=true, index)` |
| Drop | panel content | `moveIcon(id, pinned=false, index)` |

Taps fire on release (TapHandler); a drag past the threshold cancels the click. Double-click is **not** handled
(two clicks are sent). There is no keyboard or scroll handling.

**Drop index** (`dropIndex`): iterate the target list's icons in order; map drop point to each icon; with
`along` = coordinate along the flow (y for the vertical bar column, x for the panel grid rows) and `across` the
other: return the first index where `across < 0` **or** (`across < thickness` and `along < length/2`); else
`count` (append). Indices include the dragged icon itself. `moveIcon` semantics: "move an icon before the shown
icon at index, or to the end for −1".

## 5. Data sources

### What YASB does
`SystrayModel(screenName, hideIcons=[], showBattery=false, showVolume=false, showNetwork=false)` over a shared
`SystrayIcons` singleton:

- **Capture of Shell_NotifyIcon traffic**, two modes:
  1. **Hook mode** (default when `YASBTrayHook.dll` exists, host is AMD64/ARM64 and not emulated):
     - YASB creates mutex `Global\YASBTrayHookAlive` (watchdog) and an inbound message-mode named pipe
       `\\.\pipe\yasb_systray_monitor` (`PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED`,
       `PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT`).
     - Finds Explorer's `Shell_TrayWnd` (by Explorer PID), `LoadLibraryW` the DLL locally, `GetProcAddress
       "GetMsgProc"`, `SetWindowsHookExW(WH_GETMESSAGE, GetMsgProc, hDll, explorerTrayThreadId)` and posts a
       message to that thread to trigger loading; unhooks once the pipe connects. Retries every 5 s on failure.
       Skips injection if the DLL is already loaded in Explorer (`EnumProcessModulesEx`).
     - Inside Explorer the DLL **subclasses `Shell_TrayWnd`** (`SetWindowLongPtrW` GWLP_WNDPROC), sees every
       `WM_COPYDATA` (dwData 1 = `SHELLTRAYDATA{dwSignature 0x34753423, dwMessage NIM_*, NOTIFYICONDATAW}`),
       passes it on unchanged, and writes a pipe message: header `struct "=IQIIII"` = `msg_type u32, dw_data u64,
       cb_data u32, icon_w u32, icon_h u32, icon_data_size u32` (28 bytes), then the `cb_data` COPYDATA payload,
       then `icon_data_size` bytes of **RGBA** pixels (it converts the HICON with `CopyIcon`/`GetIconInfo`/`GetDIBits`
       in-process). Watchdog thread self-detaches (`FreeLibraryAndExitThread`, restores wndproc via a posted
       `WM_YASB_UNHOOK`) when the mutex disappears.
  2. **Legacy mode**: YASB creates its own top-most window of class **`Shell_TrayWnd`** (`WS_POPUP`,
     `WS_EX_TOOLWINDOW|WS_EX_TOPMOST`), sets prop `TaskbandHWND`, handles `WM_COPYDATA` itself and **forwards every
     message to the real Explorer tray** (`SendMessage`), re-asserting TOPMOST on `TaskbarCreated`.
- Messages `NIM_ADD / NIM_MODIFY / NIM_SETVERSION` → `icon_modified` (fields merged by `uFlags`: a message without
  `NIF_ICON` keeps the old icon; `NIF_TIP`, `NIF_STATE`(dwState/mask), `NIF_MESSAGE`, `NIF_INFO`, `NIF_GUID`);
  `NIM_DELETE` → removed. Icons keyed by `guidItem` (if `NIF_GUID`) else `(hWnd, uID)`. A periodic check removes
  icons whose `hWnd` is no longer a window (interval unknown).
- Each icon gets a runtime integer `iconId` (counter) and a `revision`; QML image URL
  `image://<systray provider>/<iconId>/<revision>`.
- `tip` = `szTip`, or exe name when empty. `hidden` = `dwState & NIS_HIDDEN` or no image. Hidden icons are not shown.
- Filters: `hideIcons` by exe name without `.exe` (case-insensitive); Windows' own battery/volume/network icons
  (fixed `TRAY_BATTERY/VOLUME/NETWORK_ICON_GUID`) removed unless the show* flag is true.
- **refresh()** = broadcast `RegisterWindowMessageW("TaskbarCreated")` to `HWND_BROADCAST` (`SendNotifyMessageW`) so
  every app re-adds its icons (YASB briefly suppresses its own AppBar handling around it). The widget calls it
  **once, 5000 ms after load** (QML Timer, not repeating).
- **click(iconId, button)** → `TrayIcon.send_click`: `AllowSetForegroundWindow(ownerPid)`, then
  `SendNotifyMessageW(hWnd, uCallbackMessage, wParam, lParam)`:
  - `uVersion >= 4` (NOTIFYICON_VERSION_4): `wParam = MAKEWPARAM(cursorX, cursorY)` (signed 16-bit each,
    `pack_i32`), `lParam = MAKELPARAM(msg, uID)`;
  - older: `wParam = uID`, `lParam = msg`.
  - Left: `WM_LBUTTONDOWN`, `WM_LBUTTONUP`, then `NIN_SELECT` (v4). Right: `WM_RBUTTONDOWN`, `WM_RBUTTONUP`, then
    `WM_CONTEXTMENU` (v4). Middle: `WM_MBUTTONDOWN`, `WM_MBUTTONUP`. (Exact sequence inferred from the constants
    imported; double-click sends `WM_LBUTTONDBLCLK`.)
- **menuOpen**: after a click, `_watch_menu_of(pid)` polls with a timer: true while a visible `#32768` menu, or a
  foreground popup of that pid, is showing; ends once it has been missing for a while, or when another captioned
  window / desktop (`Progman`, `WorkerW`) / taskbar is in front. Timer interval & grace times unknown — suggest
  100 ms poll, ~300 ms grace, and give up after ~1.5 s if no menu ever appeared.
- **State**: pinned flag and index per icon, keyed by `state_key` (GUID if present, else exe path), per screen.

### Native Rust plan
1. Quickest, DLL-free: the **legacy approach** — register class `Shell_TrayWnd`, create a hidden top-most window
   *before/above* Explorer's so `FindWindow("Shell_TrayWnd")` (what Shell_NotifyIcon uses) hits yours; handle
   `WM_COPYDATA` (dwData==1 → parse `SHELLTRAYDATA`; 64-bit `NOTIFYICONDATAW` layout, note hWnd is stored as a
   32-bit value in the copy data), return what Explorer would, and **forward** the same `WM_COPYDATA` to Explorer's
   window with `SendMessageTimeoutW`. Then broadcast `TaskbarCreated` so apps re-register. HICONs are
   session-global USER objects, so `GetIconInfo`+`GetDIBits` work from your process. Risks: Explorer restarts,
   apps that cache the tray HWND, and z-order races — re-assert `HWND_TOPMOST` and re-broadcast on
   `TaskbarCreated`.
2. Faithful to YASB: reuse **YASBTrayHook.dll** (MIT, signed) — create the same mutex and pipe, inject with
   `SetWindowsHookExW(WH_GETMESSAGE)` exactly as above, parse the 28-byte header + payload + RGBA. Must not run
   alongside YASB (same pipe/mutex names).
3. Also implement `NIM_SETVERSION`, `NIF_STATE`/`NIS_HIDDEN`, `NIF_GUID` identity, and dead-hwnd pruning
   (`IsWindow`, e.g. every 5 s).
4. Clicks: as above with `SendNotifyMessageW`/`PostMessageW`; call `AllowSetForegroundWindow(pid)` first, and if the
   app's menu doesn't appear in front, `SetForegroundWindow(hWnd)` on the icon's window.
5. Menu detection: `EnumWindows` / `FindWindowW("#32768")` visible + `GetForegroundWindow` PID compare.

## 6. Config / persisted settings

- Widget `Settings` (hardcoded): `hideIcons []`, `showBattery/Volume/Network false`, `iconSize 18`,
  `iconSpacing 8`, `popoutColumns 5`, `popoutCellPadding 8`, `hoverRadius 8`, colours `text`, `textSecondary`,
  `textTertiary`, `hover`; popupFont Rubik 12.
- Order/pinned state: `%LOCALAPPDATA%\YASB\services\systray\<screen_id>.json` (UTF-8, JSON; `screen_id` = screen
  manufacturer + model + serial with `\W+` stripped, upper-cased — inferred). Saved on quit (and on changes —
  inferred); saved order keeps positions of absent icons. The folder is **currently empty** on this machine, so the
  exact JSON shape is unconfirmed: looks like `{ "<state_key>": { "is_pinned": bool, "index": int }, ... }`.
  New icons with no saved state: inferred to go to the **unpinned** list (end). The Rust bar may use its own file.

## 7. Edge cases / gotchas

- The panel opens on hover even when nothing is hidden (shows "No hidden icons").
- Panel must stay open while an app's context menu is open (`keepOpen`); otherwise moving onto the menu closes it.
- `dragging` is reset manually on drop because moving an icon between lists destroys the dragged delegate before
  its drag-finished signal.
- Drag image is the raw icon; source fades to 0.3.
- Icons with `NIS_HIDDEN` vanish without being deleted; keep them in the model.
- Some apps register only on `TaskbarCreated`, hence the one-shot refresh after 5 s.
- Tooltip text may contain newlines (`szTip` up to 128 chars); the tip line is single-line — replace newlines.
- Pinned icons on the bar are 18 px with a same-size hover square (radius 8 on an 18 px square ≈ squircle-ish).
- Chevron is only drawn when unpinned icons exist, yet the widget still opens the panel on hover.
