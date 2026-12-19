# FrameDashboard, tab 0 "Dashboard" (OverviewPage.qml)

Source: `widgets\FrameDashboard\OverviewPage.qml` (779 lines). Tokens and helpers are defined in `FrameDashboard.md`.
Base text = Rubik 12 px, colour `text`, plain text, elide right. Card = rect, colour `card`, radius **18** (`cardRadius`).
Every "Label" below inherits those defaults unless stated.

## 1. Layout

```
RowLayout (spacing 10)
├─ GridLayout 3 columns (rowSpacing 10, columnSpacing 10, fillHeight)
│   row 0: [Weather 200] [You 300] [Claude 200]
│   row 1: [Time 200]    [Calendar 300] [Meters 200]
└─ Media card (implicitWidth 210, fillHeight)
```
All grid cards have `fillWidth` + `fillHeight` and the preferred widths shown (`sideColumn 200`, `middleColumn 300`).
Implicit page width ≈ 200+10+300+10+200 + 10 + 210 = **940**. The height is set by the tallest cell per row:
row 0 = max(weather ≈ 88, you **112**, claude ≈ 135 with 2 limits / ≈ 180 with 3); row 1 = calendar **250**
(time ≈ 130, meters fill). Page ≈ 112..180 + 10 + 250 ≈ **372 to 440** tall. The media card stretches to the full height.

Reference image (old, before the customisations): `C:\Users\Aspiq\.config\yasb\.github\screenshots\dashboard.png`. The
current QML differs: the meters card now has rings, not bars, and the "You" card is laid out differently.

## 2. Weather card (row 0, col 0)
- implicitHeight = row height + 32; content RowLayout (spacing **14**) **centred** in the card.
- Picture: 56×56 SVG `picture(forecast.condition)` (rasterise at 56 px).
- Column (spacing 0):
  - Temperature: `forecast.values.temp` (YASB text, e.g. `"25°C"`, decimals hidden) or `"--"` if not ready. **28 px, weight 600**.
  - Condition: `forecast.values.condition_text` (e.g. "Light drizzle") or `"No weather"`. 12 px, `textSecondary`,
    maxWidth **130**, elide.
- No interaction.

## 3. "You" card (row 0, col 1)
- implicitWidth = row + 28, implicitHeight **112**. RowLayout fills the card with **14** margins, spacing **16**.
- Avatar 84×84, vertically centred:
  - The image is `avatar.jpg` next to the page (`power.avatar` doesn't exist in YASB), decoded at 192×192,
    **PreserveAspectCrop** (cover), masked to a rounded rect of radius **12** (`cardRadius - 6`).
  - Fallback while it is not loaded: an `accent` rect with radius 12 and the first letter of the user name uppercased, **38 px weight 700**,
    `textOnAccent`, centred.
- Text column (fillWidth, vertically centred, spacing **4**):
  - User name: `power.userName || %USERNAME% || ""`, so in practice `%USERNAME%` (e.g. "Aspiq"). **20 px weight 700**.
  - Tagline: the literal text **"me think, claude do"** (hard-coded customisation), 12 px, `textSecondary`.
  - Uptime pill: `Layout.topMargin 6`, height **26**, radius **13**, colour `accent` α**0.14**, width = content + 20.
    The content is a centred row (spacing 6): icon `schedule` **15 px** `accent`; text `"up " + uptimeText(power.uptime)`, 12 px
    **weight 600**, `text`. Examples: "up 2 h 14 min", "up 3 d 5 h", "up 12 min".
- Uptime is only refreshed when the dashboard opens (`power.refresh()`). It does **not** tick while open.
  (Native: you may update it every minute; this is a harmless improvement.)

## 4. Claude card (row 0, col 2)
- implicitHeight = column + 28. The column is anchored left/right with **14** margins, vertically centred, spacing **6**.
- Header row (spacing 6): `auto_awesome` **16 px** `accent`; "Claude" **13 px weight 600**.
- One block per limit in `claudeLimits` (order: 5 hours, 7 days, then any per-model weekly limits). Each is a column, spacing **3**:
  - Row: name (fillWidth) 11 px `textSecondary`; percent `round(percent)%` **11 px weight 600** `text`.
  - Bar: full width, height **5**, radius 2.5, track `hover`; fill width = `w * min(100, percent)/100`, radius 2.5,
    colour `critical` if percent ≥ **80**, else `accent`. No animation.
  - Reset line: `"Resets in " + left` (the first line of `resetText`), 10 px `textTertiary`, hidden if `resetsAt` is 0.
    `left` = minutes until reset: `"Xd Yh"` if ≥ 1 day, `"Xh Ym"` if ≥ 1 h, else `"Xm"`. Recomputed every second from `now`.
- Empty state (no limits): `"Reading…"` while the script runs, else `"No usage yet"`, 11 px `textTertiary`.
- Error/expired states from the script are not shown (cached limits keep displaying).

## 5. Time card (row 1, col 0)
- implicitHeight = column + 32. The column is centred (spacing **4**):
  - Weekday: `Qt.locale().standaloneDayName(day)` **uppercased**, 11 px weight 600, letterSpacing **2 px**, `textTertiary`.
    It follows the Windows UI locale (the old screenshot shows Portuguese "TERÇA-FEIRA"). Native: `GetDateFormatEx(…, "dddd")`.
  - Big time row (spacing 0, centred):
    - Hours: 24 h → `HH`; 12 h → `h` (no leading zero, the AM/PM part stripped). **48 px weight 600**, `accent`.
    - `":"` **40 px weight 600** `textTertiary`, bottomMargin 4. It doesn't blink.
    - Minutes `mm` **48 px weight 600** `text`.
  - Bottom row (spacing **8**, centred):
    - AM/PM pill (12 h only): height **20**, radius 10, width = text + 14, `accent` α**0.18**; text `AP` ("AM"/"PM")
      **11 px weight 700** `accent`.
    - Date `d MMM yyyy` (e.g. "1 Dec 2026"; month abbreviation from the locale), 12 px `textSecondary`.
- Updates every 1 s (`now`).
- Current config: `clock: "auto"`. Check the Windows short time format to decide between 12 and 24 h.

## 6. Calendar card (row 1, col 1)
- implicitHeight **250**. The column fills the card with **14** margins, spacing **4**.
- Header row (leftMargin 6, bottomMargin 4, spacing 8): month `"MMMM yyyy"` **14 px weight 600**; then a holiday name
  label (fillWidth) 11 px `accent`, which shows the name of the holiday **under the pointer**, else empty.
- Weekday row (`DayOfWeekRow`, locale order; the first day of the week comes from the locale): short names (e.g. "Mon"/"seg."),
  11 px `textTertiary`, centred in 7 equal columns.
- Month grid (`MonthGrid`, fills the rest): always **6 rows × 7** (42 cells) for `now`'s month/year, with leading/trailing days
  of the adjacent months. Cells are equal-sized and the text is centred:
  - Colour: today → `textOnAccent`; another month → `textTertiary`; holiday → `accent`; else `text`.
  - Weight: today 700, holiday 600, else 400. 12 px.
  - Today: a circle of **26 px** diameter (radius 13) in `accent` behind the number.
  - Holiday (this month only): a dot of **4 px** (radius 2) centred horizontally, **10 px below** the cell centre, colour `accent`
    (`textOnAccent` if it is also today). Hovering a holiday cell sets the header label. Leaving clears it.
- No month navigation, no clicks.
- **Holidays** (`FrameWelcome\Holidays.qml`): country = the region part of the Qt locale name (`en_MY` → `MY`). Native:
  `GetUserDefaultLocaleName` → after the `-`, or `GetUserGeoID`/`GetGeoInfoEx(GEO_ISO2)` (which may differ from the
  locale region; choose deliberately). For each year shown (loaded on grid creation and year change):
  cache `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\holidays.json`, keys `"<CC>-<year>"` →
  `[{date:"yyyy-MM-dd", name}]`. On a cache miss: `GET https://date.nager.at/api/v3/PublicHolidays/{year}/{CC}`, keep only
  `global == true`, name = `localName || name`. Status 0 or ≥ 500 → not cached and retried next time; 204/404 → cached
  empty. A country code that isn't 2 letters → nothing.

## 7. Meters card (row 1, col 2)
- implicitWidth = meters + 36. The column fills with **18** margins, spacing 0. There are three **Gauge**s, each `fillHeight`, so
  they are spread evenly over the card height (each gets a third, with the content vertically centred in its slot by the RowLayout).
- Gauge = RowLayout spacing **12**:
  - Ring 52×52: track = full circle, centre (26,26), radius **23**, stroke **5**, round caps, colour `hover`.
    Value arc: same circle, starting at **12 o'clock (-90°)**, clockwise, sweep = `360 * max(0.005, min(100, v)/100)` degrees,
    stroke 5, round caps, `accent`. The sweep **animates 400 ms fadeIn** curve on each change.
  - Icon centred in the ring: **20 px** `accent`.
  - Column (spacing 0): name **10 px weight 600 letterSpacing 1.5** `textTertiary`; value `round(v)%` **18 px weight 700** `text`.
- The gauges:
  1. `memory` / "CPU" / `cpu.data.percent.total`
  2. `memory_alt` / "RAM" / `memory.data.virtual.percent`
  3. `developer_board` / "GPU" / `gpu.data.utilization`
- Values come from YASB monitors that exist only while the dashboard is open; before the first reading they are 0.

## 8. Media card (right column)
- Width **210**, full page height. The column fills with **18** margins, spacing **6**:
  1. Cover ring item 132×132, centred, bottomMargin 8:
     - Track: circle centre (66,66), radius **64**, stroke **4**, round caps, `hover`.
     - Progress arc: from 12 o'clock clockwise, sweep `360 * min(1, position/duration)` (0 if duration is 0), stroke 4, round caps,
       `accent`. It is **not animated** and moves on each position update (1 s while open).
     - Cover: a **112** px circle (radius 56), centred. The image is decoded at 224×224, cover-cropped, circle-masked.
       The placeholder is a `hover`-coloured circle with `music_note` **36 px** `textTertiary`.
  2. Title: `player.title` or `"Nothing playing"`, centred, **13 px weight 600**, elide.
  3. Album: visible if available and non-empty, 12 px `textSecondary`, centred.
  4. Artist: visible if available, 12 px **`accent`**, centred.
  5. Time: `"m:ss / m:ss"` (position / duration), visible if available and duration > 0, **11 px** `textTertiary`.
  6. A spacer that fills the remaining height.
  7. Controls row (visible if available, centred, spacing **14**). Each control is an icon text with **4 px** padding, a pointer cursor
     and a click handler:
     - `skip_previous` **18 px**, enabled = `canPrevious`, colour `text` (disabled → `textTertiary`) → `previous()`.
     - `pause`/`play_arrow` (by `playing`) **24 px**, colour **always `accent`** (the override wins even when disabled),
       enabled = `canPlayPause` → `playPause()`.
     - `skip_next` 18 px, enabled = `canNext` → `next()`.
     There is no hover visual apart from the cursor. A disabled control ignores taps (Qt disables handlers on disabled items).

## 9. Interactions summary
| target | action | result |
|---|---|---|
| holiday day cell | hover | its name appears beside the month heading (accent) |
| media controls | click | previous / play-pause / next via GSMTC |
| anything else | n/a | none (no navigation into other tabs from cards) |

## 10. Gotchas
- The "You" card is customised: there is no system/WM line and the tagline is hard-coded.
- Weather and Claude heights vary, so the row-0 height (and the whole panel height) can change when the forecast or usage arrives.
  The panel then morphs (450 ms) and the window re-`place()`s.
- The calendar always shows 6 weeks, even if the month only needs 5.
- `standaloneDayName` / `MMMM` / `MMM` follow the **UI locale**. The user's Windows is apparently Portuguese-capable (the old
  screenshot shows pt-BR), while the holiday country comes from the regional format. Use the user default locale for both.
