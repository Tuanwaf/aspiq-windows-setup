# FrameDashboard, tab 3 "Weather" (WeatherPage.qml)

Source: `widgets\FrameDashboard\WeatherPage.qml` (308 lines). Tokens and helpers are defined in `FrameDashboard.md`.
Card = `card`, radius 18. Label = Rubik 12 `text`, elide right.

## 1. Layout
ColumnLayout, spacing **10**: the "Now" card, then the "Days" card (the Days card is only visible if `forecast.days.length > 0`).
Width = `max(820, nowRow + 36)`, so it stays as wide as the Performance tab. Height ≈ now (~120 to 140) + 10 + days (~90).
Reference (old): `.github\screenshots\weather.png`.

## 2. "Now" card
- implicitWidth `max(820, nowRow.implicitWidth + 36)`, implicitHeight = nowRow + 36. The row fills with **18** margins, spacing **18**:
  1. Picture **84×84** SVG `picture(forecast.condition)`, vertically centred.
  2. Column (vertically centred, spacing 0):
     - Temp `values.temp` or `"--"`: **46 px weight 700**.
     - Condition `values.condition_text ?? "No weather"`: **14 px weight 600**, maxWidth **220**.
     - (if ready) `"Feels %1 · H %2 · L %3"` with `values.feelslike`, `values.max_temp`, `values.min_temp`: **12 px**
       `textTertiary`, maxWidth 220.
  3. A spacer (fillWidth).
  4. Right column (vertically centred, spacing **10**):
     - **Place row** (right-aligned; hidden while the search field shows; spacing 4): `location_on` **15 px** `accent`;
       name `values.location ?? "Choose a place"` 12 px **weight 600** `textSecondary`, maxWidth **240**; `edit` **14 px**,
       colour `text` when hovered else `textTertiary`, pointer cursor.
       Click on `edit` → `dashboard.open(true)` (**pins the dashboard and takes focus**), clears the field, shows it, and focuses it.
     - **Search field** (hidden by default): width **260**, padding L/R **12**, T/B **6**, insets 0, Rubik **13 px** `text`,
       placeholder `"Search a place"` in `textTertiary`. Background: a pill (radius = height/2) in `hover`.
       - Each text edit → `forecast.search(text)`. YASB debounces it (`SEARCH_DELAY_MS`) and needs a minimum number of letters (`MIN_LETTERS`).
         It queries Open-Meteo geocoding.
       - Losing focus or pressing Escape → the field hides. Escape is consumed by the field, so it doesn't close the dashboard.
     - **Results list** (visible while the field shows and `text.length >= 2`): width 260, height `min(contentHeight, 96)`
       (≈ 3.4 rows, scrolls), clip. Rows: height **28**, radius **8**, colour `hover` when hovered else transparent,
       text `name + " · " + region` at leftMargin **12**, vertically centred. Pointer cursor.
       Click → `forecast.setLocation(result)` (YASB saves the place, re-fetches, and updates every widget using id "weather",
       e.g. FrameWeather), then hides the field.
     - **Pills row** (right-aligned, visible if ready and the field is hidden, spacing **8**): 3 pills, each height **30**,
       radius 15, width = content + 22, `accent` α**0.14**. Content row (spacing 6): icon **15 px** `accent`; value
       **12 px weight 600** `text` (or `"--"`):
       `humidity_percentage` → `values.humidity`; `air` → `values.wind`; `umbrella` → `values.rain_chance`
       (YASB-formatted text, e.g. "78%", "12 km/h", "40%").

## 3. "Days" card
- implicit = daysRow + 28 (both axes). The row fills with **14** margins, spacing **6**.
- One cell per `forecast.days` entry (`forecastDays: 5`, so 5 cells including today). Each cell has fillWidth with preferredWidth 1, so the widths are equal.
  Height = column + 16, radius **14**, background `accent` α0.14 for index 0, transparent otherwise.
  The column is centred (spacing 2):
  - Day: `"Today"` for index 0 (`accent`), else `standaloneDayName(weekday, ShortFormat)` (`textSecondary`); **11 px weight 600**.
  - Picture **32×32** `picture(day.condition)`.
  - `highText + "  " + lowText` (two spaces), **12 px weight 600** `text`.
- No interaction.

## 4. Data source: YASB `WeatherForecast`
Configured with `locationId: "weather"`, `units: ThemeSettings.units` ("metric"), `hideDecimal: true`, `forecastDays: 5`,
`timeFormat: "24h"/"12h"` by `use24Hour`. The same instance config as FrameWeather, so they share one feed.
- Backend: Open-Meteo `https://api.open-meteo.com/v1/forecast` (current: temperature_2m, apparent_temperature,
  relative_humidity_2m, precipitation, weather_code, pressure_msl, wind_speed_10m, wind_direction_10m, wind_gusts_10m,
  is_day, …; daily: temperature_2m_max/min, apparent_temperature_max/min, precipitation_probability_max, weather_code, …;
  hourly too). Geocoding: `https://geocoding-api.open-meteo.com/v1/search?name=…` (YASB filters "City, Region" by the text
  after the comma, accent-insensitive).
- Place and cache: `%LOCALAPPDATA%\YASB\services\weather\locations.json` → `{"weather": {name, latitude, longitude, country,
  admin1, admin2, admin3, timezone, cached_data: <raw Open-Meteo JSON>, last_updated_ms, units}}`. The current value is Cyberjaya,
  Selangor, Malaysia (2.92281, 101.65718), Asia/Kuala_Lumpur.
- Values used: `ready`, `condition` (key like `rainyDay`), `values.temp`, `condition_text`, `feelslike`, `max_temp`,
  `min_temp`, `humidity`, `wind`, `rain_chance`, `location`; `days[]` with `weekday` (YASB uses Python `isoweekday`,
  1 = Mon … 7 = Sun), `condition`, `highText`, `lowText`; `searchResults[]` with `name`, `region`; methods `search(text)`,
  `setLocation(result)`.
- WMO code → condition key + text (from YASB `conditions.py`): 0 "Clear sky" (sunny/clear), 1 "Mainly clear", 2 "Partly
  cloudy", 3 "Overcast" (cloudy), 45 "Fog", 48 "Depositing rime fog" (foggy), 51/53/55 "Light/Moderate/Dense drizzle",
  56/57 "Light/Dense freezing drizzle" (drizzle), 61/63/65 "Slight/Moderate/Heavy rain", 66/67 "Light/Heavy freezing rain",
  80/81/82 "Slight/Moderate/Violent rain showers" (rainy), 71/73/75 "Slight/Moderate/Heavy snow fall", 77 "Snow grains",
  85/86 "Slight/Heavy snow showers" (snowy), 95 "Thunderstorm", 96/99 "Thunderstorm with slight/heavy hail". The key is
  `<kind>Day`/`<kind>Night` from `is_day` (`sunnyDay` vs `clearNight`). The exact code→kind grouping for 1/2 is
  ambiguous (probably 1 → sunny, 2 → cloudy). Verify against FrameWeather's display or pick the obvious mapping.
- Refresh period: YASB's default `updateInterval` (not set here; unknown, probably 10 to 30 min) plus the on-disk cache.
- **Native**: call Open-Meteo directly with
  `latitude, longitude, current=…, daily=…, timezone=auto, forecast_days=5, temperature_unit=celsius, wind_speed_unit=kmh`.
  Read the place from YASB's `locations.json` once, or keep your own copy. Format: temp `round()` + `"°C"`, humidity `"%d%"`,
  wind `"%d km/h"`, rain chance `"%d%"` (today's `precipitation_probability_max` or the current hour's; ambiguous which YASB uses).
  Debounce the search ~300 to 500 ms and require ≥ 2 chars.

## 5. Gotchas
- The weather **icons are SVGs** (`widgets\FrameWeather\icons\*.svg`, 10 files). Use D2D `ID2D1DeviceContext5::CreateSvgDocument`
  (Win10 1703+), or pre-rasterise them to PNG at 32/56/84 px × DPI.
- Day-name index: Qt's `standaloneDayName(n)` in QML expects 0 = Sunday … 6 (7 wraps to Sunday in practice). YASB passes isoweekday
  1..7, so Mon = 1 → "Mon", and Sun = 7 → Sunday. It works, but be careful mapping it in Rust.
- Editing the place **pins** the dashboard (it becomes focusable and closes on deactivation). Otherwise a hover-opened panel couldn't
  take keyboard input. A native port needs the same "promote to activatable window" step.
- The place row is replaced in the same column by the field and list, so the "Now" card height changes and the panel morphs while
  searching.
