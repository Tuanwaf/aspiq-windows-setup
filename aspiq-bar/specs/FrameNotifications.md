# FrameNotifications: reimplementation spec

Source: `C:\Users\Aspiq\.config\yasb\widgets\FrameNotifications\FrameNotifications.qml` (689 lines).
YASB backend (frozen Python, strings extracted from `C:\Users\Aspiq\AppData\Local\Programs\YASB\lib\library.zip`):
`core/services/notifications/center.pyc`, `windows_notification.pyc`, `toast_activation.pyc`, `core/services/dnd/dnd_api.pyc`, `dnd/status.pyc`.
QML type signatures: `C:\Users\Aspiq\AppData\Local\Programs\YASB\core\qmltypes\Yasb\plugins.qmltypes` (NotificationCenter ~line 2692, DoNotDisturb ~line 1635).

---

## 1. Purpose and placement

- A bell icon with an unread dot. Hovering it grows the left bar's shared popout panel (`layouts/Popout.qml`) containing the Windows notification-center list (grouped by app), a Do Not Disturb toggle, "Clear all", and footer links.
- **It is not listed in `config.yaml` directly.** It is embedded by `widgets/FrameStatus/FrameStatus.qml` (left bar, `bottom` slot, order: FrameSystray, **FrameStatus**, FramePowerMenu, FrameClock) as the **last cell of the status pill** (FrameStatus.qml lines 823-833):
  - The pill is a `Column` with spacing 0 of cells `itemSize` = **30 x 30** px; the pill is `Rectangle` with padding **4** around the column, `radius: width / 2`, colour `colors.card`. Cells top to bottom: sound, network, Bluetooth (hidden without adapter), battery (hidden without battery), **notifications**.
  - The notifications cell is a 30x30 `Item`; `FrameNotifications` is `anchors.centerIn` that cell.
  - FrameStatus lists it in `popoutParts: [soundPart, networkPart, bluetoothPart, batteryPart, notificationsPart]`, so the frame's popout logic (`frame.qml` `popoutWidgetAt`) treats it as its own popout target.
- Related (not embedding it, but sharing the same backend): `FrameToasts` (right bar, top) uses its own `NotificationCenter` + `DoNotDisturb` instances to show new-notification cards and keeps Windows' DND at `"priority"` to hide native banners. `FrameUtilities` also has a DND toggle. The native port should share one notification service and one DND service across all three.

## 2. Bar visual (the bell)

Root `Item` sizes:
- `shown = !settings.hideEmpty || count > 0`; `hideEmpty` default **false**, so always shown.
- `implicitWidth = shown ? label.implicitWidth : 0` = **iconSize = theme.bar.iconFont.pixelSize = 16**; `implicitHeight` = **16**. So the widget is a 16x16 box centred in the 30x30 pill cell (offset 7,7).
- `label` item: 16x16, `y = round((parent.height - height)/2)`, horizontally centred.

Glyph (`Text`):
- text: `"notifications_off"` when `quiet` else `"notifications"` (Material Symbols ligature names; see codepoints table below).
- font: family `theme.bar.iconFont.family` = **"Material Symbols Rounded"**, weight **400**, `variableAxes` from theme (unset in matugen.qml => font defaults: FILL 0, GRAD 0, opsz auto), pixelSize **16**.
- colour: `colors.text`.
- Text is placed at (0,0) inside the 16x16 label (no explicit centering; Qt Text box with a 16px icon font is ~16px tall, so effectively fills it).

Unread dot (`Rectangle`, objectName "dot"):
- x = `parent.width - 6` = **10**, y = **-1**, **6 x 6**, radius **3** (circle).
- colour `settings.badgeColor` = `colors.critical` (`#ffb4ab`, alpha 1).
- visible when `center.notifications.length > 0` (count of notifications in the list, not WNF count).
- No count number on the bar; no animation.

`quiet` = `dnd.status === "alarms"` (Windows "Alarms only" focus profile). `"priority"` is treated as NOT quiet because FrameToasts itself sets priority to hide native banners.

Accessibility: `Accessible.name = "Notifications, <count>"`.

## 3. The popout panel

Hosted by the shared left-bar `Popout.qml` (specced separately). Relevant facts: panel adds `padding: 16` around the contents on all sides, `fillet 18`, `cornerRadius 24`, opens when the pointer is over the widget's bounds (here **only the 16x16 bell**, not the whole 30x30 cell — see gotchas), `closeDelay 80` ms, `hoverMargin 16`; grow uses `spatialDuration 500` ms, bezier `[0.38, 1.21, 0.22, 1]`; contents fade in 300 ms `[0.34, 0.88, 0.34, 1]`, out 200 ms `[0.34, 0.8, 0.34, 1]`. The panel is centred along the bar on the widget's centre (clamped to `fillet` from the bar ends). Panel fill = bar colour (`colors.background`).
The popout `Component` is only instantiated while the panel shows; `Component.onCompleted` sets `now = Date.now()` and calls `center.refresh()` (forces a re-read of the notification list each time the panel opens).

### 3.1 Settings (fonts / colours used inside)

| name | value |
|---|---|
| popupWidth | **364** (contents width; panel adds 16 each side => panel depth 396) |
| popupHeight | **544** (max contents height) |
| popupFont | Rubik, 13 px, normal |
| popupSmallFont | Rubik, 12 px, normal |
| popupTitleFont | Rubik, 16 px, weight 600 |
| appNameFont | Rubik, 12 px, weight 600 |
| notificationTitleFont | Rubik, 13 px, weight 600 |
| timeFont | Rubik, 11 px |
| attributionFont | Rubik, 11 px |
| popupIconFont | Material Symbols Rounded, weight 400 (sizes set per use) |
| emptyIconSize | 28 |
| popupTextColor | `colors.text` |
| popupSecondaryTextColor | `colors.textSecondary` (= text @ alpha 0.78) |
| popupSecondaryBackgroundColor | `colors.backgroundSecondary` (= background darker 1.18) |
| popupDividerColor | `colors.divider` (text @ 0.14) - declared, unused |
| popupHoverColor | `colors.hover` (text @ 0.10) |
| popupSelectedColor | `colors.selected` (text @ 0.12) |
| popupCardColor | `colors.card` (= background darker 1.45) |
| popupCardBorderColor | `colors.cardBorder` (text @ 0.12) |

Theme colour derivation (matugen.qml, seed `#93b7dd`, regenerated from wallpaper): `text` = hsla(seedHue, seedSat*0.55, 0.9, 1); `background` = hsla(seedHue, seedSat, min(seedLightness, sat<0.08 ? 0.21 : 0.26), 1); `card` = Qt.darker(background, 1.45) (i.e. HSV value / 1.45); `backgroundSecondary` = darker 1.18; `accent` = same as `text`; `critical` `#ffb4ab`; `warning` `#eccf79`; `success` `#78e278`.

### 3.2 Reusable sub-controls

**IconButton** (header DND button, group X, card X):
- size `iconSize + 12` square (default iconSize 14 => **26x26**; with iconSize 12 => 24x24 unless overridden).
- background Rectangle radius **4**; colour: hovered => `hover`; else checked => `selected`; else transparent.
- glyph: centred, `popupIconFont`, pixelSize `iconSize`, colour `text`, opacity **1** if checked or hovered else **0.6**.
- `opacity: enabled ? 1 : 0.4`.
- Tooltip: shown while hovered and `tip != ""`, delay **500 ms** (Qt Controls ToolTip; style is FluentWinUI3 — match a small dark rounded tooltip).
- Left click => `clicked`. Cursor: default arrow (no cursorShape set).

**TextButton** (Clear all, N more / Show less, Turn off, footer links):
- Rectangle, `implicitWidth = row.implicitWidth + 16`, height **28**, radius **14** (pill).
- colour: hovered => `hover`, else transparent. `opacity: enabled ? 1 : 0.4`.
- Row centred, spacing **5**: optional glyph (`popupIconFont`, **14 px**, colour `text`, visible only if glyph != ""), then label (`popupSmallFont` 12 px; colour `text` when hovered, else `textSecondary`).
- Cursor: pointing hand. Left click => `clicked`.

### 3.3 Layout (ColumnLayout, spacing 0)

`listHeight = groups.length > 0 ? min(column.implicitHeight, popupHeight - header.implicitHeight - quietBanner.implicitHeight - footer.implicitHeight - 28) : 140`

1. **Header** RowLayout: fill width, preferredWidth **364**, leftMargin **4**, bottomMargin **10**, spacing **8**:
   - "Notifications" (`popupTitleFont`, `text`).
   - Count badge (visible if count > 0): width `max(20, countText.implicitWidth + 12)`, height **20**, radius **10**, colour `selected`; centred number, `timeFont` (11 px), colour `text`.
   - Spacer (fill).
   - DND IconButton (visible if `dnd.available`): glyph `"notifications_off"` if quiet else `"notifications"`; `checked = quiet`; tip "Turn off do not disturb" / "Do not disturb"; click => `dnd.setStatus(quiet ? "priority" : "alarms")`.
   - TextButton "Clear all" with glyph `"clear_all"` (visible if count > 0); click => `center.clearAll()`.
   - Header implicit height is driven by the 28-px TextButton (or 26 px IconButton when no notifications).
2. **Quiet banner** (visible only when quiet): fill width, height **36** (0 when hidden), bottomMargin **10** (0 when hidden), radius **10**, colour `selected`. Inner RowLayout: leftMargin **12**, rightMargin **4**, spacing **8**: glyph `"notifications_off"` 16 px `text`; label "Do not disturb is on" (`popupSmallFont`, `text`, elide right, fill); TextButton "Turn off" (no glyph) => `dnd.setStatus("priority")`.
3. **List area** Item: fill width, height `listHeight`.
   - **Empty state** (groups empty): Column centred, width `parent.width - 32`, spacing **10**:
     - Circle **56x56**, radius **28**, colour `backgroundSecondary`; centred glyph `"notifications_active"` if `center.allowed` else `"notifications_off"`, `popupIconFont` **28 px**, colour `textSecondary`.
     - Text centred, word-wrap, `popupFont` 13 px, `textSecondary`: allowed => "You're all caught up"; not allowed => "Notification access is turned off in Windows privacy settings".
     - The area is **140 px** tall in this state.
   - **List** (`Flickable`, fills area, clip, `StopAtBounds` = no overscroll bounce, vertical `ScrollBar {}` overlaid on the cards' right edge; visible while scrolling or hovered — Fluent style).
     - Inner Column width `max(0, list.width - 6)` (6 px kept for the scrollbar, always, even without overflow — deliberate to avoid a height feedback loop), spacing **14** between app groups.
4. **Footer** RowLayout: fill width, topMargin **10**, spacing **4**: TextButton glyph `"settings"` "Settings" => run `explorer.exe ms-settings:notifications`; spacer; TextButton glyph `"open_in_new"` "Notification center" => `center.openNotificationCenter()` (backend: shell-open `ms-actioncenter:`).

### 3.4 App group (one per `appId|appName` key, in order of first appearance in the newest-first list)

Column, width = list column width, spacing **6**:
- **Group header** RowLayout spacing **8**:
  - App icon Image 16x16 (leftMargin **4**), `sourceSize 16x16`, visible if `icon != ""`.
  - App name (`appName` or "Other"), `appNameFont` (12 px / 600), `textSecondary`, plain text, elide right, fill width.
  - TextButton (visible if group has > 1 items): glyph `"expand_less"` when open else `"expand_more"`; text "Show less" when open else "`<hidden>` more" (hidden = items - 1). Click => toggle `expanded[key]`.
  - IconButton glyph `"close"`, iconSize **12** (=> 24x24), tip "Clear <appName or 'these'>"; click => `center.clearApp(appId)`.
- **Cards**: if open, all items; else only the newest (`items.slice(0,1)`).

`expanded` is a plain map keyed by group key, held in the widget (survives panel close/reopen while YASB runs; not persisted).

### 3.5 Notification card

Outer Item: width = group width; height = `face.height + (stacked ? 8 : 0)`; `stacked = index === 0 && hidden > 0` (collapsed group with more items).
- **Stack shadow card** (when stacked, drawn behind): x **12**, y **8**, width `parent.width - 24`, height = face height, radius **10**, colour `card`, border **1** `cardBorder`, opacity **0.6**.
- **Face**: width full, height `body.implicitHeight + 20`, radius **10**, border **1** `cardBorder`; colour = `card`, or when hovered `Qt.tint(card, hover)` (= card blended with text colour at 10%: `card*(0.9) + text*0.1`). Cursor pointing hand.
- **Body** ColumnLayout at x **10**, y **10**, width `face.width - 20`, spacing **8**:
  1. **Hero image** (if `hero != ""`): fill width, height `round(width / 2)`, aspect **crop** (cover), clipped (square corners, no rounding), async, decoded at 2x width.
  2. RowLayout spacing **10**:
     - **Logo** 36x36, aligned top, visible if `logo != ""`: aspect-crop (cover) image (decoded 72x72); if `logoCircle` masked to a circle (radius 18), else square.
     - ColumnLayout spacing **2**, fill width:
       - RowLayout spacing **6**: title (`title` or group appName; `notificationTitleFont` 13/600; `text`; plain; elide right; fill) - age text (`timeFont` 11 px, `textSecondary`) - IconButton glyph `"close"` iconSize 12, **forced 22x22**, tip "Dismiss", always visible => `center.dismiss(id)`.
       - Body text (if non-empty): `popupSmallFont` 12 px, `textSecondary`, plain, wrap, **max 4 lines**, elide right on last line.
       - Attribution (if non-empty): `attributionFont` 11 px, `textSecondary`, plain, single line, elide right.
  3. **Inline image** (if `image != ""`): fill width, height `min(160, naturalHeight * width / max(1, naturalWidth))`, aspect **fit**, left-aligned, async.

Age function (refreshed by a **30000 ms** repeating timer while the panel is open, plus once on open): seconds = max(0, (now - time)/1000); `< 60` => "now"; `< 3600` => "`floor(s/60)`m"; `< 86400` => "`floor(s/3600)`h"; else "`floor(s/86400)`d".

## 4. Interactions

| Where | Action | Effect |
|---|---|---|
| Bell | hover (pointer within the 16x16 bell bounds) | opens shared popout (Popout.qml rules) |
| Bell | **right click** | `center.openNotificationCenter()` => shell-open `ms-actioncenter:` (Windows notification center flyout) |
| Bell | left click | nothing (MouseArea accepts only right button) |
| Header DND button | left click | toggle DND: quiet => `setStatus("priority")`; else `setStatus("alarms")` |
| Header "Clear all" | left click | `center.clearAll()` |
| Quiet banner "Turn off" | left click | `setStatus("priority")` |
| Group "N more"/"Show less" | left click | toggle expansion of that app group |
| Group X | left click | `center.clearApp(appId)` |
| Card | **left click** | `center.activate(id)` (launch the toast's action/app) |
| Card | **middle click** | `center.dismiss(id)` |
| Card X | left click | `center.dismiss(id)` |
| Footer "Settings" | left click | `explorer.exe ms-settings:notifications` |
| Footer "Notification center" | left click | shell-open `ms-actioncenter:` |
| List | mouse wheel / drag | scroll (Flickable, stop at bounds); scrollbar draggable |
| Any IconButton | hover 500 ms | tooltip |

No keyboard handling beyond accessibility actions. No right-click on cards. No drag-to-dismiss.

## 5. Data sources

### 5.1 What the QML gets (`NotificationCenter`, Yasb module)
Properties: `count` (int, from WNF total), `notifications` (list, newest first), `allowed` (bool: listener access granted), `doNotDisturbAvailable`, `doNotDisturb`. Methods: `refresh()`, `clearAll()`, `clearApp(appId)`, `dismiss(id)`, `activate(id)`, `setDoNotDisturb(bool)`, `openNotificationCenter()`.

Each entry (from `center._entry`): `id` (int64, UserNotification.Id), `appId` (AUMID), `appName` (display name), `title`, `body`, `attribution`, `time` (ms since epoch; toast `displayTimestamp` if present, else `CreationTime`), `icon` (app icon URL from YASB's icon service, "" if none), `logo` (file URL of the `appLogoOverride` image), `logoCircle` (bool, `hint-crop="circle"`), `hero` (file URL, `placement="hero"`), `image` (file URL of first inline image).

### 5.2 How YASB reads them (backend `WindowsNotificationEventListener`, a QThread with its own asyncio loop)
1. `UserNotificationListener.Current.RequestAccessAsync()`; if status != `Allowed` => logs "Notification access is turned off, the notification list will be emptied", `allowed = false`.
2. **Change detection is WNF, not the WinRT `NotificationChanged` event**: `RtlSubscribeWnfStateChangeNotification` on `WNF_SHEL_NOTIFICATION_TOTAL` (Win11, u32 total count) with fallback `WNF_SHEL_NOTIFICATIONS` (Win10 unread badge). Callback reads the u32 buffer, skips unchanged values, emits a count update and schedules a refresh after `REFRESH_DELAY` (exact value not recoverable from strings; assume a few hundred ms debounce).
3. Refresh: `GetNotificationsAsync(NotificationKinds.Toast)`, sorted by `CreationTime` **descending**. For each: `AppInfo.AppUserModelId`, `AppInfo.DisplayInfo.DisplayName`, `PackageFamilyName`; texts from `Notification.Visual.GetBinding(KnownNotificationBindings.ToastGeneric).GetTextElements()` — first = title, rest joined with "\n" as body (attribution excluded).
4. Richer fields (images, attribution, hint-crop, displayTimestamp, launch args, activationType) come from the raw toast XML: `ToastNotificationManager.History.GetHistory(aumid)` (newest `count` toasts for that app), each `Content.GetXml()` parsed; matched to listener items by their texts (`_pop_toast`). XPaths: `visual/binding/text[@placement="attribution"]`, `visual/binding/image[@placement=...]` (`appLogoOverride`, `hero`, inline = no placement; legacy `ToastImageAndText*` templates handled), `toast@launch`, `toast@activationType`, `toast@displayTimestamp`.
5. Image `src` resolution: `file:` / absolute path => file (must exist); `ms-appx:///` => package install folder (`Package.InstalledPath`); `ms-appdata:///local/` => `%LOCALAPPDATA%\Packages\<PackageFamilyName>\LocalState\`; `http(s)` => the copy Windows downloaded, found under registry `HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications\wpnidm\<subkey>` (values `Url` and `LocalPath`); otherwise "".
6. `dismiss(id)` => `listener.RemoveNotification(id)`. `clearApp(aumid)` => `ToastNotificationManager.History.Clear(aumid)` then remove any leftovers by id. `clearAll()` => same for every app / `ClearNotifications()`.
7. `activate(id)` (`toast_activation.py`): by `activationType`: `protocol` (or launch looks like `scheme:`) => shell-open the launch URI; `foreground`/`background` => find the app's toast activator CLSID (registry `HKCR\AppUserModelId\<aumid>\CustomActivator`, else Start-menu shortcut property `PKEY_AppUserModel_ToastActivatorCLSID`, else AppxManifest `ToastNotificationActivation@ToastActivatorCLSID`), `CoCreateInstance(CLSCTX_LOCAL_SERVER)` and call `INotificationActivationCallback::Activate(aumid, launchArgs, NULL, 0)` after `AllowSetForegroundWindow(ASFW_ANY)`; if nothing takes it => `show_app` (shell-open `shell:AppsFolder\<aumid>`). Whether activation also removes the notification is not certain from strings (a "handled" flag exists) — Windows itself removes activated toasts for most apps; verify.
8. `openNotificationCenter()` => ShellExecute `ms-actioncenter:`.

### 5.3 Do Not Disturb (`DoNotDisturb` type, backend `DndService`)
- `status`: `"disabled"`, `"priority"`, `"alarms"`, or `"unknown"` (no Focus Assist). `available` = status != unknown; `active` = status != disabled.
- Read/write via undocumented COM `QuietHoursSettings` (CLSID `{f53321fa-34f8-4b7f-b9a3-361877cb94cf}`, interface `IQuietHoursSettings` `{6bff4732-81ec-4ffb-ae67-b6c1bc29631f}`, `CLSCTX_LOCAL_SERVER`): `get_UserSelectedProfile` / `put_UserSelectedProfile` with profile ids `Microsoft.QuietHoursProfile.Unrestricted` (disabled), `Microsoft.QuietHoursProfile.PriorityOnly` (priority), `Microsoft.QuietHoursProfile.AlarmsOnly` (alarms). (CLSID/IID are the well-known public values; the "b6c1" fragment is in the pyc strings. Verify.)
- Change notification: WNF `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED` (commonly listed as `0x0D83063EA3BF5075` — verify), plus a single-shot timer re-read.

### 5.4 Native Rust plan
- Crate `windows` with features `UI_Notifications`, `UI_Notifications_Management`, `Data_Xml_Dom`, `ApplicationModel`, `Foundation`, `Foundation_Collections`, `Win32_System_Com`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`.
- Listener: `UserNotificationListener::Current()?.RequestAccessAsync()?.get()` (call once from a thread; needs the user to allow "Notification access" in Settings > Privacy & security > Notifications; consent stored under `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener`). Then `GetNotificationsAsync(NotificationKinds::Toast)`.
- **Do not rely on `UserNotificationListener.NotificationChanged`** — it requires package identity and fails for unpackaged Win32 apps (that is why YASB uses WNF). Options: (a) WNF via `ntdll!RtlSubscribeWnfStateChangeNotification` on `WNF_SHEL_NOTIFICATION_TOTAL`/`WNF_SHEL_NOTIFICATIONS` (state-name constants must be taken from a public WNF list; verify on this build 26300), (b) cheap polling of `GetNotificationsAsync` every 1-2 s comparing id sets, or (c) give the app sparse-package identity. Recommend (a) with (b) as fallback.
- Toast XML: `ToastNotificationManager::History()?.GetHistoryWithId(aumid)` (`GetHistory(appId)`), `Content()?.GetXml()`; parse with any XML crate (`roxmltree`).
- Activation: COM `INotificationActivationCallback` (`windows::Win32::UI::Notifications`), ShellExecuteW for `ms-actioncenter:`, `ms-settings:notifications`, protocol launches, `shell:AppsFolder\<aumid>`.
- App icons: resolve from AUMID (packaged: `AppInfo.DisplayInfo.GetLogo(size)` stream; Win32: Start-menu shortcut icon via `SHGetFileInfo`/`IShellItemImageFactory` on `shell:AppsFolder\<aumid>`).
- DND: COM `IQuietHoursSettings` (define the vtable manually), WNF for change events.
- Data volume is small; refresh on WNF change and on every panel open (like YASB).

## 6. Config / persisted settings
- None written by the widget. `expanded` group state is in-memory only.
- DND status lives in Windows (Focus Assist / Do Not Disturb profile), shared with FrameToasts and FrameUtilities.
- Clearing/dismissing mutates Windows' notification center (persistent, system-wide).

## 7. Edge cases / gotchas
1. **Hover hit area is only 16x16** (the FrameNotifications item, centred in its 30x30 pill cell). `frame.qml popoutWidgetAt` checks `part.contains(...)` on the part's own bounds; the 7-px ring around the bell in the pill opens nothing. Replicate exactly or knowingly widen to 30x30.
2. "Quiet" means **Alarms only**, not Priority. Turning DND *off* sets **priority**, never "disabled", because FrameToasts hides Windows banners by keeping priority. The header DND button shows `notifications` (not `notifications_off`) when not quiet.
3. `dnd.available` false (no Focus Assist) hides the header DND button; the banner never shows then.
4. Groups are keyed by `appId|appName`; an app with an empty name shows "Other". Group order = order of each app's newest notification.
5. `listHeight` subtracts a fixed **28** for margins (header bottom 10 + footer top 10 + 8?) but not the quiet banner's 10-px bottom margin — the panel can exceed 544 by ~10 px when quiet. Replicate the formula literally.
6. Column width always reserves 6 px for the scrollbar.
7. Body text is plain text (no markup), max 4 lines with ellipsis; titles/attribution single line with ellipsis.
8. Images load asynchronously; card heights change as hero/inline images arrive (inline height depends on the image's natural aspect, capped at 160).
9. The age clock only ticks while the panel is open (30 s), and the list is force-refreshed every open.
10. The badge dot uses `notifications.length` (listener list, empty when access denied) while `count` comes from WNF — they can disagree when access is off.
11. Popup only instantiated while shown; any per-open state (scroll position) resets each time.
12. Card colour on hover is a tint (alpha blend of text @10% over card), not a translucent overlay on the panel.

### Material Symbols glyphs used (QML uses ligature names; DirectWrite also applies the font's `liga` feature, so drawing the name string works. Codepoints for direct use — verify against the installed font's codepoints file)

| name | codepoint |
|---|---|
| notifications | U+E7F4 |
| notifications_off | U+E7F6 |
| notifications_active | U+E7F7 |
| clear_all | U+E0B8 |
| close | U+E5CD |
| open_in_new | U+E89E |
| settings | U+E8B8 |
| expand_more | U+E5CF |
| expand_less | U+E5CE |
