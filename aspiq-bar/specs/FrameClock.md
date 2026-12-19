# FrameClock — reimplementation spec

Sources: `C:\Users\Aspiq\.config\yasb\widgets\FrameClock\FrameClock.qml` (251 lines),
`widgets\FrameWelcome\Holidays.qml` (holiday singleton), `widgets\FrameWelcome\ThemeSettings.qml` (`use24Hour`).
Qt Quick Controls `MonthGrid`/`DayOfWeekRow` come from the **Basic** style shipped in YASB
(`AppData\Local\Programs\YASB\lib\PyQt6\Qt6\qml\QtQuick\Controls\Basic\`).

## 1. Purpose and placement

* Time stacked vertically in a capsule: hours / minutes / AM-PM (or hours / minutes in 24 h mode).
* Hover → shared popout panel with weekday, full date, a month calendar with month navigation and public holidays.
* Bar: `frame-left` (edge `left`, 48 px). Slot: **bottom**, last widget (order: FrameSystray, FrameStatus,
  FramePowerMenu, FrameClock) → it sits at the very bottom, its bottom edge 12 px (`bottomPadding`) above the bar's end.
  Slot spacing between widgets 14.

## 2. Bar visual

Properties: `pillColor = card` (≈ `#162D46` now), `pillWidth = 38`, `pillPadding = 10`.
Time font: bar font **Rubik**, **13 px, weight 600**; AM/PM line **12 px, weight 600**.
Colors: hours & minutes `text` (≈ `#DEE5ED`); AM/PM `textSecondary` (text @ 0.78).

* Column of lines (no spacing), each horizontally centered:
  * 12 h (current, see §5): `["hh AP", "mm", "AP"]` → line 1 = `Qt.formatTime(now, "hh AP")` with trailing
    `\s*(AM|PM)` removed → **zero-padded 12-hour hour** (`09`, `12`); line 2 = `mm` (`05`); line 3 = `AP` → `AM`/`PM`
    (upper-case).
  * 24 h: `["HH", "mm"]` → `21`, `05`.
* Widget `implicitWidth = max(38, column.implicitWidth + 8)`; `implicitHeight = column.implicitHeight + 2×10`.
  (The widget box is the full 48 px bar width.)
* Capsule: centered in the widget box, `width = max(38, column width + 8)` (38 in practice: "PM" at 12 px ≈ 19–20 px,
  "00" at 13 px ≈ 16 px), `height = widget height`, `radius = width/2` (= 19) → stadium shape. x = (48 − 38)/2 = 5.
* Column centered in the capsule.
* Heights: Rubik line height 1.185 em → 13 px ≈ 15.4, 12 px ≈ 14.2 → 12 h column ≈ 45 px, widget ≈ **65 px**;
  24 h ≈ 31 px column, ≈ 51 px widget. Qt on Windows may round each line's ascent/descent to integers — calibrate
  against YASB (ambiguous ±1–2 px).
* No hover/pressed visuals; no cursor change.

## 3. Popout panel

Container behaviour: Popout.qml (hover opens immediately, closes 80 ms after leaving, padding 16, corner radius 24,
grow 500 ms cubic-bezier(0.38,1.21,0.22,1), fade-in 300 ms (0.34,0.88,0.34,1), fade-out 200 ms (0.34,0.8,0.34,1)).
Content recreated each open; on creation it resets the shown month/year to the current month.

Font: popup font **Rubik**; chevrons in **Material Symbols Rounded**.
Content width = 7 × 34 = **238** px (grid preferredWidth; holiday rows also 238) → panel depth 270.

ColumnLayout `spacing: 8`, top to bottom:
1. **Weekday**: `Qt.locale().standaloneDayName(now.getDay())` (long form, e.g. `Saturday`), 12 px weight 400,
   `textSecondary`.
2. **Date**: `Qt.formatDate(now, "MMMM d, yyyy")` → `December 19, 2026`; **20 px weight 600**, `text`.
3. **Month header** (RowLayout, `Layout.topMargin: 6`, default RowLayout spacing **5**):
   * `"<standaloneMonthName(shownMonth)> <shownYear>"` → `December 2026`, fillWidth, 13 px weight 600, `text`.
   * `chevron_left` (U+E5CB) and `chevron_right` (U+E5CC): icon font **12 px**, `textSecondary`, leftPadding 8,
     rightPadding 8 (hit area = glyph + 16 px wide). Click → `showMonth(−1)` / `showMonth(+1)` (wraps years via
     `new Date(year, month + offset, 1)`). No hover color, no cursor change.
4. **Day-of-week row** (Basic `DayOfWeekRow`, fillWidth = 238): `spacing 6`, `topPadding 6`, `bottomPadding 6`.
   7 cells, each width `(238 − 6×6)/7 ≈ 28.86`, height = text height. Delegate: locale short day name
   (`Sun Mon Tue Wed Thu Fri Sat` for en-MY), 11 px weight **400** (the custom delegate sets its own font, so Basic's
   `font.bold` is not used), `textTertiary` (text @ 0.58), centered.
   First day of week from the locale: **Sunday** here (`HKCU\Control Panel\International\iFirstDayOfWeek = 6`).
5. **Month grid** (Basic `MonthGrid`), preferred size **238 × 180** (7×34, 6×30), month/year = shown month.
   Basic style: `spacing 6` (row and column) → cell size `(238 − 36)/7 ≈ 28.86` × `(180 − 30)/6 = 25`; cell pitch
   ≈ 34.86 × 31. Always 6 rows × 7 columns, starting at the week that contains the 1st (leading/trailing days of
   adjacent months are shown).
   Day delegate (text centered in its cell, 12 px):
   * today (`date.toDateString() === now.toDateString()`): text color `textOnAccent` (= the frame `background`
     color ≈ `#204165`), weight 600, with a **26×26 circle** (radius 13) of `accent` centered behind it (26 > the
     25 px cell height, so it overflows 0.5 px top/bottom).
   * other month: `textTertiary`, weight 400 (custom delegate removes Basic's `opacity: 0` for these).
   * holiday (in this month): `accent`, weight 600, plus a **4×4 dot** (radius 2) horizontally centered,
     1 px above the cell's bottom, color `accent` (`textOnAccent` if today). Holiday dots only for days in the shown
     month; text color for an out-of-month holiday is tertiary (month check comes first), weight still 600.
   * otherwise `text`, weight 400.
   * Precedence: today > other month > holiday > normal.
   * No hover or click on days.
6. **Holiday list** — one RowLayout per holiday in the shown month (sorted by date), `preferredWidth 238`,
   `spacing 8`: day number (preferredWidth 20, right-aligned, 11 px weight 600, `accent`) and name (fillWidth, plain,
   elide right, 11 px, `textSecondary`). Each row is a ColumnLayout child, so 8 px between rows.

## 4. Interactions

| input | action |
|---|---|
| hover on clock | open panel |
| click on chevron left/right in panel | previous / next month |
| anything else | nothing (no click/right-click/scroll actions; bar menu suppressed on widgets) |

## 5. Data sources

### Time
* `now` updated by `refresh()`: `now = new Date()`; single-shot timer interval
  `60000 − seconds×1000 − ms` → fires exactly at the next minute boundary, then re-arms. Started on creation.
* **Rust:** `GetLocalTime`; `SetTimer`/waitable timer to the next minute boundary. Also refresh on
  `WM_TIMECHANGE`, `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`) and `WM_SETTINGCHANGE` ("intl") — YASB doesn't, but a
  minute-boundary timer drifts/stalls across sleep.

### 12/24 h
`use24Hour = ThemeSettings.use24Hour`: settings `clock` = `"auto"` (current) → 24 h iff the locale's short time format
contains `H`. Windows short time here: `h:mm tt` (`sShortTime`, en-MY) → **12 h**. `"24h"`/`"12h"` force it.
**Rust:** `GetLocaleInfoEx(LOCALE_NAME_USER_DEFAULT, LOCALE_SSHORTTIME)` and check for `H`.

### Names and calendar locale
Qt's system locale on Windows reads the user's regional settings: day/month names, first day of week.
**Rust:** `GetLocaleInfoEx` with `LOCALE_SDAYNAME1..7` (long; note 1 = Monday), `LOCALE_SABBREVDAYNAME1..7`,
`LOCALE_SMONTHNAME1..12`, `LOCALE_IFIRSTDAYOFWEEK` (0 = Monday … 6 = Sunday). `standaloneMonthName` vs format name:
use `LOCALE_SMONTHNAME*` (for English identical). The date line uses the fixed pattern `MMMM d, yyyy` with locale month
names — don't use the locale's long date pattern (`dddd, d MMMM, yyyy` here).

### Holidays (`Holidays` singleton)
* Country = region part of the Qt locale name upper-cased (`en_MY` → `MY`); skip if not 2 letters.
* Cache file: `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\holidays.json`, JSON object
  `{ "<CC>-<year>": [ {date: "yyyy-MM-dd", name}, … ] }`. Currently `{"MY-2026":[]}` (Nager.Date has no Malaysia data
  → empty list cached, so nothing shows).
* `load(year)` called when the grid is created and whenever its **year** changes (not on month change). Each
  `country-year` is asked once per session. Cached → use it. Else HTTP
  `GET https://date.nager.at/api/v3/PublicHolidays/<year>/<CC>`:
  * status 0 (offline) or ≥ 500 → forget, retry next time that year is shown;
  * 200 → keep entries with `global == true`, name = `localName || name`;
  * 204/404/other → empty list;
  * then merge into memory and write back to the cache file (read-modify-write of the whole object).
* `inMonth(year, month)` → sorted `{day, name}`; `nameOn(date)` lookup by `yyyy-MM-dd`.
* **Rust:** WinHTTP (or `ureq`) on a worker thread; same cache file format (or the app's own data dir); country from
  `GetUserDefaultGeoName` / `LOCALE_SISO3166CTRYNAME`.

## 6. Config / persisted settings
* Read: `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` → `clock` (`auto`|`24h`|`12h`).
* Read/write: `...\FrameWelcome\holidays.json` (cache, above).

## 7. Edge cases / gotchas
* The 12 h hour is **zero-padded** (`hh`), unlike Windows' `h:mm tt` — `09`, not `9`.
* AM/PM text comes from Qt's `AP` → always `AM`/`PM` in English upper-case, regardless of the Windows `tt` strings.
* The `replace(/\s*(AM|PM)$/, "")` only matters because `"hh AP"` is used to force 12 h hours; port as plain
  `hour12` zero-padded.
* `shownMonth`/`shownYear` live on the widget, reset only when the panel content is created. Navigating then
  closing/reopening returns to the current month.
* Holidays are loaded for the grid's year only; the month header shows names from cache once the async request
  completes (the grid and list update when `names` changes).
* Today's circle uses `textOnAccent` for the number, which is the dark frame colour.
* Panel content does not live-update the date line until the minute tick (same `now`).
* Midnight rollover: the minute timer updates `now`, so weekday/date/today highlight update at 00:00 if the panel is
  open; shownMonth does not follow.
* Cell sizes are fractional (28.857 px); Qt positions with fractional coordinates (text may snap). Use the same math
  and let DirectWrite render at subpixel positions, or round consistently.
