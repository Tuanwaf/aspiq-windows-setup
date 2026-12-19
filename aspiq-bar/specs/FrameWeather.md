# FrameWeather: reimplementation spec

Source: `C:\Users\Aspiq\.config\yasb\widgets\FrameWeather\FrameWeather.qml` (216 lines) + `icons\*.svg` (10 files).
YASB backend: `WeatherForecast` type (`plugins.qmltypes` ~line 4492), Python `core/services/weather/{api,forecast,location,conditions}.pyc` in `C:\Users\Aspiq\AppData\Local\Programs\YASB\lib\library.zip`. Cache file: `%LOCALAPPDATA%\YASB\services\weather\locations.json`.

---

## 1. Purpose and placement — IMPORTANT

- A vertical-bar weather widget: just the condition picture on the bar (no temperature text, despite the file's comment), with now + 5-day forecast in the left bar's shared popout panel.
- **FrameWeather is NOT in `config.yaml`** (left bar widgets: FrameKomorebiControl, FrameKomorebi, FrameTaskbar / FrameActiveWindow / FrameSystray, FrameStatus, FramePowerMenu, FrameClock). No other widget instantiates `FrameWeather {}`. So in the current setup **it is not visible anywhere**.
- What *is* used: its **icons folder**. `FrameDashboard` (top-bar dashboard) resolves weather pictures from `../FrameWeather/icons/` (FrameDashboard.qml lines 113-124) and runs its own `WeatherForecast { locationId: "weather"; forecastDays: 5; hideDecimal: true; units: ThemeSettings.units }` ("Matches FrameWeather, so both share one fetch"). `FrameWelcome` also creates a `WeatherForecast { locationId: "weather" }`.
- Porting priority: implement the **shared weather service + SVG icon set** (needed by the dashboard spec); the bar widget/popout below is optional (only if the user adds it to the bar).

## 2. Bar visual

- Root: `implicitWidth = iconSize = 20`, `implicitHeight = column.implicitHeight + 4` = 20 + 4 = **24**.
- Column centred, spacing 2, one Image: **20x20**, horizontally centred, `sourceSize 20x20` (SVG rasterised at 20 px), source = `picture(forecast.condition)`.
- Before data arrives `condition` is presumably "" / "default" => `sunny-day.svg`.
- No hover state, no click handlers. Popout opens on hover via the frame (whole 20x24 box is the hit area).
- Unused declared properties: `textColor`, `valueFont` (Rubik 12/600), not drawn.

## 3. Popout contents (in left bar's shared Popout.qml: padding 16, fillet 18, corner 24; animations per that spec)

ColumnLayout spacing **6** (width = widest child; no fixed width):
1. Location line: `values.location` if `hasLocation` else "Choose a place in YASB's Weather widget"; Rubik 12 px, `colors.textSecondary`.
2. (if `ready`) RowLayout spacing **12**:
   - Image **44x44** (`sourceSize 44x44`), current condition picture.
   - ColumnLayout spacing 0: `values.temp` — Rubik **28 px weight 600**, `colors.text`; `values.condition_text` — 12 px, `textSecondary`.
3. (if ready) "Feels like `{feelslike}`, min `{min_temp}`, max `{max_temp}`" — 12 px `textSecondary`.
4. (if ready) "Humidity `{humidity}`, wind `{wind}`" — 12 px `textSecondary`.
5. (if ready) GridLayout topMargin **6**, columns 4, columnSpacing 12, rowSpacing **4**; each day is one item spanning all 4 columns (so effectively a vertical list with 4 px gaps). Per day RowLayout spacing **12**:
   - Day name: width **72**, "Today" for index 0 else `Qt.locale().standaloneDayName(weekday, ShortFormat)` (e.g. "Sat"), 12 px `text`.
   - Image **18x18** condition picture.
   - High: fill width, right-aligned, `highText`, 12 px `text`.
   - Low: width **36**, right-aligned, `lowText`, 12 px `colors.textTertiary`.
   - 5 rows (forecastDays 5).
- Fonts: `theme.popup.font.family` = Rubik.
- No interactions inside (no buttons, no scrolling, no location search here — location is chosen in YASB's own Weather widget or the dashboard's WeatherPage).

## 4. Interactions
- Hover => popout (shared panel). Nothing else (no click, scroll, keys).

## 5. Data source

### 5.1 YASB `WeatherForecast` (shared "feed" per locationId+units+days; all widgets with the same settings share one fetch)
Settings used: `locationId "weather"`, `units` = `ThemeSettings.units` (from `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json` `"units": "metric"`), `forecastDays 5`, `hideDecimal true`, `updateInterval` not set (YASB's Weather widget default is **3 600 000 ms** = 1 h; backend clamps to 60 000..86 400 000; assume 1 h). `timeFormat` default "24h".
Optional `place` (null here) => `setLocation(place)`; otherwise the saved place for `locationId` is used.

Exposed: `hasLocation`, `location` (map), `loading`, `error`, `updated`, `ready`, `values` (map of preformatted strings), `condition` (picture key), `current`, `days` (list), `hours`, `upcoming`, `unitLabels`; methods `refresh()`, `setLocation(map)`, `clearLocation()`, `search(text)`.

`values` keys (strings): `location`, `temp`, `feelslike`, `min_temp`, `max_temp`, `humidity`, `pressure`, `precipitation`, `precipitation_probability`, `rain_chance`, `snow_chance`, `wind`, `wind_dir`, `cloud`, `uv`, `condition_text`, `is_day`, `sunrise`, `sunset`. Temperatures formatted rounded half-up (`hideDecimal`) with a degree sign (the YASB Weather widget formats `"${value}°"`; whether the backend appends "C"/"F" is not certain from the strings — verify by checking dashboard output; recommended: `"27°"`). Humidity like `"92%"`, wind like `"4 km/h"` (value + unit).
`days[i]` fields: `weekday` (ISO 1=Mon..7=Sun, from `date.isoweekday()`), `condition`, `text`, `high`, `low`, `highText`, `lowText` (e.g. "30°", "25°"), `feelsLikeHigh/Low(Text)`, `sunrise/sunset(Text)`, precipitation etc.

### 5.2 HTTP (Open-Meteo, no API key)
- Forecast: `GET https://api.open-meteo.com/v1/forecast` with query:
  - `latitude`, `longitude` (saved place)
  - `current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,precipitation,rain,showers,snowfall,weather_code,cloud_cover,pressure_msl,wind_speed_10m,wind_direction_10m,wind_gusts_10m`
  - `hourly=temperature_2m,apparent_temperature,relative_humidity_2m,dew_point_2m,precipitation_probability,precipitation,rain,showers,snowfall,weather_code,cloud_cover,pressure_msl,visibility,wind_speed_10m,wind_direction_10m,wind_gusts_10m,uv_index,is_day`
  - `daily=weather_code,temperature_2m_max,temperature_2m_min,apparent_temperature_max,apparent_temperature_min,sunrise,sunset,daylight_duration,uv_index_max,precipitation_sum,rain_sum,showers_sum,snowfall_sum,precipitation_hours,precipitation_probability_max,wind_speed_10m_max,wind_gusts_10m_max,wind_direction_10m_dominant`
  - `forecast_days=5`, `timezone=auto`
  - imperial only: `temperature_unit=fahrenheit`, `wind_speed_unit=mph`, `precipitation_unit=inch` (metric: celsius/kmh/mm defaults).
  - Header `User-Agent: YASB/<version>`; transfer timeout `TIMEOUT_MS` (value not recovered; use ~15 s). On failure retries after `RETRY_MS` (value not recovered; use ~5 min) and keeps the cached forecast.
  - (The field lists are taken from the cached response in `locations.json`, which shows exactly these `current`/`hourly`/`daily` keys.)
- Geocoding (location search, used by YASB's Weather widget / dashboard, not by FrameWeather): `GET https://geocoding-api.open-meteo.com/v1/search?name=<text>&count=<n>&language=<lang>&format=json`; supports "City, Region" filtering client-side by accent-folded prefix match on admin1/admin2/admin3/country/country_code.

### 5.3 Persisted location + cache (`%LOCALAPPDATA%\YASB\services\weather\locations.json`, written by YASB, JSON indent 2, ensure_ascii false)
```json
{
  "weather": {
    "name": "Cyberjaya", "latitude": 2.92281, "longitude": 101.65718,
    "country": "Malaysia", "admin1": "Selangor", "admin2": "Sepang", "admin3": "",
    "timezone": "Asia/Kuala_Lumpur",
    "cached_data": { ...full Open-Meteo response... },
    "last_updated_ms": 1797668307792,
    "units": "metric"
  }
}
```
- Keyed by `locationId`. `values.location` = `name` (the region string is "admin3, admin2, admin1, country" non-empty parts — exactly which parts appear in `location` is not certain; the dashboard spec should confirm).
- On start the cached forecast is shown immediately if it covers all requested fields and `units` match; fetch again when `now - last_updated_ms >= updateInterval`.
- Native port: read this file for the place (and cache), so the user's chosen location (Cyberjaya) carries over; write back in the same format.

### 5.4 Condition mapping (WMO `weather_code` + `is_day` => picture key + text), from `conditions.pyc`
Picture key = `<kind>Day` / `<kind>Night`, except sunny at night = `clearNight`. Unknown codes => `default` + "Unknown".

| codes | kind | text |
|---|---|---|
| 0 | sunny | Clear sky |
| 1, 2, 3 | cloudy | Mainly clear, Partly cloudy, Overcast |
| 45, 48 | foggy | Fog, Depositing rime fog |
| 51, 53, 55, 56, 57 | drizzle | Light/Moderate/Dense drizzle, Light/Dense freezing drizzle |
| 61, 63, 65, 66, 67, 80, 81, 82 | rainy | Slight/Moderate/Heavy rain, Light/Heavy freezing rain, Slight/Moderate/Violent rain showers |
| 71, 73, 75, 77, 85, 86 | snowy | Slight/Moderate/Heavy snow fall, Snow grains, Slight/Heavy snow showers |
| 95, 96, 99 | thunderstorm | Thunderstorm, ... with slight hail, ... with heavy hail |

(Codes inferred from the standard WMO table and the text order in the pyc; that 1 "Mainly clear" maps to *cloudy* rather than sunny is per the string grouping — verify if exactness matters.) The current condition uses `current.is_day`; days use day pictures (presumably `is_day = true`).

Picture key -> file (FrameWeather `pictures` map): sunnyDay `sunny-day.svg`; clearNight `clear-night.svg`; cloudyDay `cloudy-day.svg`; cloudyNight `cloudy-night.svg`; foggyDay/foggyNight `foggy.svg`; drizzleDay/Night `drizzle.svg`; rainyDay `rainy-day.svg`; rainyNight `rainy-night.svg`; snowyDay/Night `snowy.svg`; thunderstormDay/Night `thunderstorm.svg`; default `sunny-day.svg`.

### 5.5 Native Rust plan
- HTTP: `ureq` or `reqwest` (blocking on a worker thread) + `serde_json`; or WinHTTP via `windows` crate. No auth, no permissions; only outbound HTTPS.
- Timer: fetch at startup if cache stale, then every 1 h; retry on failure.
- Render SVGs with Direct2D `ID2D1DeviceContext5::CreateSvgDocument` (supports `linearGradient` with `gradientTransform` and `stop-opacity`, used by these files) at the target size (20/44/18 px), or pre-rasterise with `resvg`. The icons are full-colour (orange/yellow sun gradients `#ed6e23`→`#fbb448`, blue-grey cloud gradients `#c6d8f5`→`#89afd1`), 48x48 viewBox; not tinted by the theme. `rainy-night.svg` uses `xmlns:xlink` (check D2D handles `xlink:href` gradient references; resvg does).
- Day names: `GetDateFormatEx`/`GetLocaleInfoEx(LOCALE_SABBREVDAYNAME*)` for the user locale (standalone short names).

## 6. Config / persisted settings
- Reads: `ThemeSettings.units` (FrameWelcome settings.json), `locations.json` entry `"weather"`.
- Writes (via YASB backend): `locations.json` cache/timestamps (and the place if `place` were set; it's null).

## 7. Edge cases / gotchas
1. Widget is currently unused on the bar — don't spend effort before the dashboard needs the service.
2. Shared feed semantics: multiple consumers with same locationId+units+days must share one fetch and one cache entry; differing `forecastDays` (YASB's own Weather widget default 7) would create a separate feed but still the same `locations.json` entry (cache `covers()` check decides reuse).
3. No location => popout shows only the "Choose a place…" line; bar shows the default sunny picture.
4. `hideDecimal` rounds half up (Math.round semantics: floor(x + 0.5)), also for negatives (-2.5 => -2).
5. `ready` false while the first fetch is pending and no cache — only the location line shows.
6. Times in the response are local to `timezone=auto` (the place's timezone), not the PC's; "Today" = index 0 of `daily.time` regardless of the PC's date.
7. Cached JSON contains `°C` stored as UTF-8 (shows as mojibake when read as ANSI) — read as UTF-8.
