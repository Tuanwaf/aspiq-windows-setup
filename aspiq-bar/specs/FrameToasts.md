# FrameToasts — reimplementation spec

Source: `~/.config/yasb/widgets/FrameToasts/FrameToasts.qml` (286 lines), the drawer `layouts/FrameDrawer.qml`,
`widgets/FrameWelcome/ThemeSettings.qml` (for `toastTimeout`), and YASB's `NotificationCenter` / `DoNotDisturb`
backends (`core/qmltypes/Yasb/plugins.qmltypes`; compiled `core/services/notifications/*`, `core/services/dnd/*`).

## 1. Purpose and placement

Caelestia-style notification popups: each **new** Windows notification appears as a card in a drawer that slides out
of the **upper end of the right border bar** (`frame-right`, `edge: right`, 10 px thick, **top** slot). Cards
leave after a timeout; hovering a card holds it. A new notification from an app that already has a card replaces
that card and counts ("App · 3 new"). Click a card to open it (activates the toast in its app), the cross or a middle
click to dismiss the card only (the notification stays in Windows' notification centre).

To avoid double popups it sets Windows' Do Not Disturb to **"priority only"**, which keeps notifications flowing into
the centre without Windows' own banners.

The widget has **zero size** on the bar (`implicitWidth/Height: 0`) — there is no hover zone; the drawer is opened
only by new notifications. Instances exist on every screen's bar, but only the **primary** one (`screens[0].name ===
bar.screenName`) collects notifications and changes DND.

## 2. Properties

| property | value |
|---|---|
| timeout | `ThemeSettings.toastTimeout` = **6000** ms (0 = no cards, and native banners come back) |
| maxShown | 4 |
| cardWidth | 340 |
| suppressNative | true |
| cardColor | `card` |
| textColor | `text` |
| secondaryColor | `textSecondary` |
| tertiaryColor | `textTertiary` |
| font | Rubik (`theme.popup.font.family`), 12 px |
| iconFont | Material Symbols Rounded (`theme.popup.iconFont.family`), 14 px, weight 400 |
| quiet | `dnd.status === "alarms"` |

Theme tokens (`themes/matugen.qml`, see `src/theme.rs`): `bg = hsl(H,S,min(L, S<0.08?0.21:0.26))` of the wallpaper
seed, `tint = hsl(H, S*0.55, 0.9)`; `text = tint`, `textSecondary = tint@0.78`, `textTertiary = tint@0.58`,
`card = darker(bg, 1.45)` (RGB/1.45). Drawer colour = bar colour = `background` = bg.
`Qt.lighter(card, 1.15)` for hover: HSV value × 1.15 (card's V is low, so simply RGB × 1.15, hue/sat kept).

Glyph: `close` (U+E14C / U+E5CD, same outline).

## 3. Drawer

`FrameDrawer { bar; align: "start"; keepOpen: shown.count > 0; barHoldsOpen: false; closeDelay: 200;
title: "Frame Toasts" }`, other defaults: `endMargin 40`, `fillet 18`, `cornerRadius 24`, `padding 16`,
`spatialDuration 450`, `spatialCurve [0.38,1.21,0.22,1]`, `fadeDuration 220`, `hoverMargin 16`.

- Position (right edge, vertical): window `y = bar.top + endMargin − fillet` = bar top + **22**; the panel's straight
  part starts 40 px below the bar's top end. Window height `ceil(length + 36)`, `length = contentHeight + 32`;
  depth `targetDepth = 340 + 32 = 372`; window width `ceil(372*1.15)` = 428; `x = bar.left − width`.
- Grows leftwards with fillets (18) into the bar and 24 px outer corners, drop shadow (black, opacity 0.5, blur 0.8,
  blurMax 24). Open: `reveal` 0→1 450 ms bezier (0.38,1.21,0.22,1) + content opacity 0→1 220 ms bezier (0.2,0,0,1).
  Close: 247.5 ms / 132 ms bezier (0.05,0.7,0.1,1); then hidden after two empty frames.
- Opened with `open(false)` (no focus, `WindowDoesNotAcceptFocus`) whenever `collect()` adds at least one card.
  Re-opening while shown does nothing more (contents just change).
- `barHoldsOpen: false`: the bar beside it does not hold it, and it does not become the bar's `lastOpened`.
- Stays open while `shown.count > 0` or the pointer is on the panel (+16 px). When the last card goes, `keepOpen`
  turns false → `release()` → after **200 ms** closes unless the pointer is on the panel.
- When cards are added/removed while visible, `length` changes and the window is re-placed (`place()`) — it grows
  **downwards** from the fixed top position (align start). The change in size is not animated (contents jump).
- A press inside the drawer window but outside the panel body closes it (even with cards; they'll still be in
  `shown`, and the next new notification reopens it). Ambiguous whether intended; faithful port does the same.

## 4. Card layout

Content: `ColumnLayout { spacing: 8 }` with one card per `shown` row, row 0 at the top (newest at the top).

Card = `Rectangle`:
- width **340**, height = row height + 24, radius **18**; colour `card`, or `Qt.lighter(card, 1.15)` while hovered
  (no animation). Hand cursor over the whole card.
- `RowLayout` margins **12**, spacing **12**:
  1. **logo** (only when `logo` non-empty): 40x40, top-aligned, `PreserveAspectCrop`, sourceSize 80x80. Not
     clipped to a circle by the QML (YASB reports `logoCircle` separately but this widget ignores it) — square image.
  2. `ColumnLayout` (fillWidth, spacing **2**):
     - header `RowLayout` (fillWidth, spacing **6**):
       - app icon (only when `icon` non-empty): 14x14, sourceSize 28x28.
       - app label: fillWidth, 11 px, `textSecondary`, elided; text `count > 1 ? "<appName> · <count> new" :
         appName` (appName falls back to "Notification").
       - close glyph: 14 px Material Symbols, `textTertiary` → `text` while hovered; hand cursor; tap → remove card.
     - title (if non-empty): fillWidth, **13 px weight 600**, `text`, elided (single line).
     - body (if non-empty): fillWidth, 12 px, `textSecondary`, word wrap, **max 3 lines**, elided at the end.
- Labels: plain text (no rich text), elide right.

## 5. Logic

State: `seen` (map id → true), `primed` (false until 3 s after load), `shown` (ListModel rows: `nid, app, count,
appName, title, body, icon, logo`).

`collect()` (called on each `center.notificationsChanged` when primary, and once by the 3000 ms startup timer):
```
fresh = []
for n in center.notifications:          // newest first
    if seen[n.id]: continue
    seen[n.id] = true
    if primed && !quiet && timeout > 0: fresh.push(n)
for n in reverse(fresh):                // oldest new one first → ends up lowest
    app = n.appId + "|" + n.appName
    count = 1
    if a row in shown has row.app == app: count += row.count; remove that row
    shown.insert(0, {nid: n.id, app, count, appName: n.appName || "Notification", title, body, icon, logo})
while shown.count > 4: remove last row (oldest)
if fresh non-empty: drawer.open(false)
```
- Notifications present in the first 3 s are marked seen and never shown. In quiet mode (DND "alarms") or with
  `timeout == 0`, new ones are marked seen and never shown later either.
- `remove(nid)`: removes the row with that nid.
- Per-card timer: interval `timeout` (6000), running while the card is **not hovered**; stopping and restarting it
  restarts the full interval (QML Timer semantics). Fires → `remove(nid)`.
- Merging resets the card's timer (new row = new delegate).
- Removing a notification in Windows' centre does **not** remove its card (only new ids are considered).

## 6. Interactions

| input | action |
|---|---|
| left click on card | `center.activate(nid)` then remove the card |
| middle click on card | remove the card |
| click on the close glyph | remove the card |
| hover card | lighter colour, pauses (and later restarts) its timeout |
| press in drawer window outside the panel | close drawer |

No right-click, scroll, drag or keyboard handling. Gotcha: the close glyph's `TapHandler` and the card's `TapHandler`
can both see a tap on the glyph (both take passive grabs), so in YASB clicking the cross may **also activate** the
notification. Verify against the running YASB; recommended port behaviour: cross = dismiss only.

## 7. Data sources

### 7.1 `NotificationCenter`
API: `count`, `notifications` (list, newest first), `allowed`, `doNotDisturbAvailable`, `doNotDisturb`; signals
`notificationsChanged`, `countChanged`; methods `refresh()`, `clearAll()`, `clearApp(aumid)`, `dismiss(id)`,
`activate(id)`, `setDoNotDisturb(bool)`, `openNotificationCenter()` (`ms-actioncenter:`).
Entry keys (from `NotificationCenter._entry`): `id` (uint), `appId` (AUMID), `appName`, `title`, `body`, `icon`
(app icon as an image URL from YASB's icon service, by AUMID), `logo` (toast's `appLogoOverride` image file),
`logoCircle` (its `hint-crop="circle"`), `image` (hero/inline image), `attribution`, `timestamp`.

How YASB reads them (one shared listener thread):
- `Windows.UI.Notifications.Management.UserNotificationListener.Current`, `RequestAccessAsync()` (if access is off,
  the list is empty and `allowed` false — Settings › Privacy › Notifications), `GetNotificationsAsync(
  NotificationKinds.Toast)`, sorted by `CreationTime` descending.
- Change detection: **WNF** state `WNF_SHEL_NOTIFICATION_TOTAL` (Win11; falls back to `WNF_SHEL_NOTIFICATIONS` on
  Win10) via `ntdll!RtlSubscribeWnfStateChangeNotification`; the buffer's u32 is the count; on change it schedules
  a refresh after `REFRESH_DELAY`. (`UserNotificationListener.NotificationChanged` only works for packaged apps,
  hence WNF.)
- Text: `notification.Notification.Visual.GetBinding(KnownNotificationBindings.ToastGeneric).GetTextElements()`;
  first = title, the rest = body (attribution text excluded).
- Display name / package family from `notification.AppInfo.DisplayInfo.DisplayName`, `AppUserModelId`.
- Images: the toast's XML via `ToastNotificationManager.History.GetHistory(aumid)` → `GetXml()`, matching toast by
  position; `<image placement="appLogoOverride">` → logo; image `src` resolved to a local file: `file:`,
  `ms-appx:` (package install folder), `ms-appdata:///local/` (`%LOCALAPPDATA%\Packages\<family>\LocalState`), web
  images only when Windows cached them (`HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications\wpnidm`
  → `LocalPath`, `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpnidm`); otherwise "".
- `activate(id)`: reads the toast's `launch` and `activationType`: `protocol` → `ShellExecute(launch)`;
  foreground/background → the app's registered **toast activator** COM class (`HKCR\AppUserModelId\<aumid>\
  CustomActivator`, the Start-menu shortcut's `PKEY_AppUserModel_ToastActivatorCLSID`, or the package's
  `AppxManifest.xml` `ToastNotificationActivation/@ToastActivatorCLSID`) → `CoCreateInstance(CLSCTX_LOCAL_SERVER)`
  → `INotificationActivationCallback::Activate(aumid, launch, NULL, 0)`, with `AllowSetForegroundWindow(ASFW_ANY)`;
  if nothing takes it, open the app (`shell:AppsFolder\<aumid>`). The widget then removes only its card; whether
  the notification also leaves Windows' centre is not visible in the strings (`activate` does not obviously call
  `RemoveNotification`) — ambiguous, verify.
Rust: `windows` crate `UI::Notifications::Management::UserNotificationListener`, `UI::Notifications::*`,
`Data::Xml::Dom`; WNF via `ntdll` (`RtlSubscribeWnfStateChangeNotification`, undocumented — the 64-bit state ids are
published in WNF name tables; e.g. look up `WNF_SHEL_NOTIFICATION_TOTAL`); fallback: poll `GetNotificationsAsync`
every 1–2 s and diff ids. Unpackaged Win32 apps can use `UserNotificationListener` (YASB does).

### 7.2 `DoNotDisturb`
`status`: "disabled" | "priority" | "alarms" | "unknown"; `available` = not unknown; `setStatus(s)`.
YASB: undocumented COM `IQuietHoursSettings` (CLSID_QuietHoursSettings, `CLSCTX_LOCAL_SERVER`),
`get/put_UserSelectedProfile` with `Microsoft.QuietHoursProfile.Unrestricted` / `.PriorityOnly` / `.AlarmsOnly`;
changes via WNF `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED`. Commonly published ids: CLSID
`{f53321fa-34f8-4b7f-b9a3-361877cb94cf}`, IID `{6bff4732-81ec-4ffb-ae67-b6c1bc29631f}` — verify on build 26300.

`hideNativeBanners()` (on DND `availableChanged`/`statusChanged`, `timeoutChanged`, and at the 3 s prime):
```
if !primary || !suppressNative || !dnd.available: return
if timeout > 0 && status == "disabled": setStatus("priority")
else if timeout == 0 && status == "priority": setStatus("disabled")
```
Consequences: the user can't keep DND fully "off" while the bar runs (it flips back to priority at once); "alarms"
(set by FrameUtilities' DND tile) is left alone and makes the widget quiet. Priority-only also lets apps on the
user's priority list show native banners — those would then appear twice.

## 8. Config / persisted settings
- `toastTimeout` from `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` (6000 now).
  Changes at runtime re-run `hideNativeBanners`.
- Windows' Focus Assist profile is changed persistently (it stays "priority" after the bar exits).

## 9. Edge cases and gotchas
- Only notifications that **arrive after** the first 3 s are shown; ids are tracked in memory only (a restart marks
  everything currently in the centre as seen).
- `seen` never shrinks (grows for the app's lifetime; negligible).
- Grouping key is `appId|appName`; apps with empty AUMID and the same display name merge.
- Cards are capped at 4; the oldest (bottom) card drops when a fifth arrives.
- The drawer is non-activating; clicking a card must not steal focus from the foreground app except through the
  activated app's own foreground (use `WS_EX_NOACTIVATE`, and `AllowSetForegroundWindow(ASFW_ANY)` before activation).
- Pomodoro toasts from FrameUtilities (YASB's `Notifier.toast`) arrive through Windows and show as cards here; in the
  native port, either send a real toast under the app's AUMID (then it also lands here) or inject a card directly.
- With notification access denied, nothing ever shows (no error UI).
- The window grows downward when cards are added and its width (428) includes 15 % slack beyond the panel depth.
- `logo` is drawn square (crop), even for `hint-crop="circle"` logos.
