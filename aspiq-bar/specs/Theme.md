# Theme: themes/matugen.qml, the matugen folder, fonts

Sources: `~/.config/yasb/themes/matugen.qml` (generated), `matugen/yasb-theme.template`, `matugen/config.toml`,
`matugen/apply.ps1`, `matugen/tacky-colors.template`, `matugen/tacky-colors.txt`,
`matugen/yasb-theme.template.orig-colors` (the upstream yasbelestia template, unused), YASB's
`core/qml/Yasb/Themes/Theme.qml` (defaults), `widgets/FrameWelcome/install-fonts.ps1`.

## 1. How the colours are derived

Everything is computed from **one input colour**: matugen's `primary_container` role (dark or light mode as picked)
for the current wallpaper, written into the template as `{{colors.primary_container.default.hex}}` (`default` = the
mode passed with `-m`). Call it `P`. At the time of writing `P = #93b7dd`.

Let `H, S, L` = HSL of P (Qt `hslHue` is 0..1, and -1 for achromatic, hence `Math.max(0, H)`).
`Qt.darker(P, 1.0)` is a no-op (just a colour conversion). Two base colours:

```
FRAME = hsla(H, S,        min(L, S < 0.08 ? 0.21 : 0.26), 1)   // deep shade of P, lightness capped
INK   = hsla(H, S * 0.55, 0.90,                            1)   // light, desaturated tint of the same hue
```
`Qt.darker(c, f)` = convert to HSV, divide V by f (hue/saturation kept), convert back.
`Qt.alpha(c, a)` = same colour with alpha a.

| token | formula | meaning | value for P=#93b7dd (approx.) |
|---|---|---|---|
| `text` | INK | main text/icons | #DEE5ED |
| `textSecondary` | INK a0.78 | secondary text | #DEE5ED @ 0.78 |
| `textTertiary` | INK a0.58 | weak text | #DEE5ED @ 0.58 |
| `textDisabled` | INK a0.38 | disabled | #DEE5ED @ 0.38 |
| `textOnAccent` | FRAME | text on an accent fill | #204165 |
| `background` | FRAME | the frame, all panels, menus | #204165 |
| `backgroundSecondary` | darker(FRAME, 1.18) | placeholders, a step darker | #1B3755 |
| `card` | darker(FRAME, 1.45) | cards inside panels | #162D46 |
| `cardBorder` | INK a0.12 | card outline | |
| `border` | INK a0.16 | outlines of popups/menus/guide | |
| `divider` | INK a0.14 | separators | |
| `hover` | INK a0.10 | hover overlay | |
| `pressed` | INK a0.14 | pressed overlay | |
| `selected` | INK a0.12 | selected overlay | |
| `control` | darker(FRAME, 1.25) | button fill | #193451 |
| `controlHover` | darker(FRAME, 1.12) | button hover | #1C3A5A |
| `controlPressed` | darker(FRAME, 1.60) | button pressed | #14293F |
| `controlBorder` | INK a0.12 | button outline | |
| `accent` | INK | accent (same as text!) | #DEE5ED |
| `success` | `#78e278` (fixed) | | |
| `warning` | `#eccf79` (fixed) | | |
| `critical` | `{{colors.error.default.hex}}` | currently `#ffb4ab` | |
| `smoke` | not set -> YASB default `#000000` a0.3 | overlay behind nested popups | |

(Worked values: P -> H 210.8 deg, S 0.521, L 0.722. FRAME = hsl(210.8, 0.521, 0.26) = rgb(32,65,101).
INK = hsl(210.8, 0.287, 0.90) = rgb(222,229,237).) The comment in the template: "everything follows the frame colour,
which is always dark" - even in `-m light` the frame is capped at L 0.26, so the theme is effectively always dark;
light mode only changes which `primary_container` matugen returns.

Note there is no light/dark branch in the template: `theme.dark` (YASB's `Application.styleHints.colorScheme`)
only affects controls that read Windows' mode (e.g. Fluent menu highlight colours, see Frame-core 7.2).

### Native equivalent
Compute these tokens in Rust from P (HSL/HSV maths above; match Qt's integer rounding within +-1). Get P by running
matugen yourself and reading JSON instead of parsing the generated QML:
```
matugen image <wallpaper> -t <scheme> -m <mode> --source-color-index 0 --dry-run --json hex
-> { colors: { primary_container: { dark: {color:"#.."}, default: {color:"#.."}, light: {...} }, error: {...}, ... },
     base16, image, is_dark_mode, mode, palettes }
```
(verified with matugen 4.2.0 on this PC; `default` == the `-m` mode). Use `colors.primary_container.default.color`
and `colors.error.default.color`. Keep writing `themes/matugen.qml` only if YASB must remain usable as a fallback.

## 2. Non-colour tokens (matugen.qml sections)

| section | key | value |
|---|---|---|
| bar | background / border | `colors.background` / `colors.border` |
| bar | font | family **Rubik**, pixelSize **13** (weight default 400) |
| bar | iconFont | family **Material Symbols Rounded**, pixelSize **16**, weight **400** (no variableAxes -> font defaults FILL 0, GRAD 0, opsz 24) |
| popup | background / border | `colors.background` / `colors.border` |
| popup | radius / gap | 8 / 8 |
| popup | openDuration / closeDuration | 180 ms / 140 ms |
| popup | font / iconFont | Rubik / Material Symbols Rounded, weight 400 (sizes set by each widget) |
| menu | background / border | `colors.background` / `colors.border` |
| menu | radius | 8 |
| menu | font | Rubik, pixelSize **12** |
| menu | openDuration | 150 ms |

Anything not set falls back to YASB's `Theme.qml` defaults (Segoe UI / Segoe Fluent Icons, `#202020` etc.) - not
relevant once every widget names the theme tokens.

## 3. The matugen folder

| file | role |
|---|---|
| `config.toml` | matugen config. `[config]` empty. `[templates.yasb]` input `{yasb}/matugen/yasb-theme.template` -> output `{yasb}/themes/matugen.qml`. `[templates.tacky]` input `{yasb}/matugen/tacky-colors.template` -> output `{yasb}/matugen/tacky-colors.txt`. `{yasb}` is a placeholder replaced by apply.ps1. |
| `yasb-theme.template` | the theme above with `{{colors.primary_container.default.hex}}` and `{{colors.error.default.hex}}`. |
| `yasb-theme.template.orig-colors` | upstream mapping (text=on_surface, background=primary_container, card=surface_container, accent=primary, ...). Unused; kept as a reference. |
| `tacky-colors.template` | `active={{colors.primary.default.hex}}`, `inactive={{colors.outline_variant...}}`, `stack={{colors.secondary...}}`, `monocle={{colors.tertiary...}}`, `floating={{colors.on_surface_variant...}}` |
| `tacky-colors.txt` | generated (gitignored). Current: `active=#aed3fa inactive=#42474e stack=#bac8d9 monocle=#f9c687 floating=#c2c7ce` |
| `apply.ps1` | the driver, below |
| `local.ps1` (optional, absent here) | extra per-PC targets |
| `scheme.txt` (legacy) | old storage of scheme/mode; migrated into settings.json by ThemeSettings |

### apply.ps1 `-Scheme <id> -Mode <dark|light> [-Image <path>]`
Defaults `scheme-smart`, `dark`. Steps:
1. Wallpaper = `-Image` if given (FrameWallpapers passes the Wallpaper Engine preview), else
   `HKCU:\Control Panel\Desktop\WallPaper`. With Wallpaper Engine this is a snapshot it writes, e.g.
   `%APPDATA%\Microsoft\Windows\Themes\WallpaperEngineOverride_randomOVKVIX.jpg` (random suffix changes per
   wallpaper). Empty -> error exit 1.
2. matugen = `Get-Command matugen` (here `C:\Users\Aspiq\.local\bin\matugen.exe`, v4.2.0) else
   `%USERPROFILE%\.cargo\bin\matugen.exe`.
3. **Scheme resolution for `scheme-smart` (customised):** probe
   `matugen image <wp> -t scheme-smart -m <mode> --source-color-index 0 --dry-run --json hex`, read
   `colors.primary_container.<mode>.color`, compute HSL saturation; `sat < 0.08` -> `scheme-monochrome`, else
   `scheme-fidelity`. (Non-hex / failure -> treated as grey -> monochrome.) Any explicit scheme is used as is.
4. Writes `%TEMP%\yasbelestia-matugen.toml` = config.toml with `{yasb}` -> `$env:YASB_CONFIG_HOME` or
   `%USERPROFILE%\.config\yasb` (forward slashes), then
   `matugen image <wp> -c <tmp toml> -m <mode> -t <scheme> --source-color-index 0` -> writes `themes/matugen.qml`
   and `matugen/tacky-colors.txt`. Non-zero exit -> exits with it.
5. tacky-borders: if `%USERPROFILE%\.config\tacky-borders\config.yaml` and tacky-colors.txt exist, regex-rewrites
   `  active_color:\n    colors: [..]` -> `["<active>", "<active>"]`, same for `inactive_color`, and
   `stack_color: "..."`, `monocle_color: "..."`, `floating_color: "..."`. Writes only if changed (tacky-borders
   reloads itself via `watch_config_changes`).
6. komorebi borders: config = `$env:KOMOREBI_CONFIG_HOME\komorebi.json` or `%USERPROFILE%\komorebi.json`; replaces
   `"single"|"stack"|"monocle"|"floating"|"unfocused": "#rrggbb"` with active/stack/monocle/floating/inactive; if
   `komorebi` process runs: `komorebic border-colour -w <kind> <R> <G> <B>` for each of the five (decimal bytes).
7. `local.ps1 -Matugen <exe> -Wallpaper <path> -Mode <m> -Scheme <resolved> -Preview:<bool>` if present.
8. Prints `"<scheme> <mode>"`.

Run with `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <apply.ps1> ...` by:
FrameWallpaperSync (on every wallpaper change incl. startup), FrameWallpapers (with `-Image`, primary monitor only),
the welcome guide's Colours settings, and the launcher's `:` theme actions. YASB then sees `themes/matugen.qml`
change and swaps the theme into the running bars (Frame-core 3.8).

Cost: two matugen runs (probe + real) plus PowerShell start-up: ~1-3 s per recolour.

### Native equivalent
- Keep matugen.exe as the colour engine (pure Rust alternative: `material-colors` crate implementing
  SchemeFidelity/Monochrome/TonalSpot... from a quantized image - a bigger job, only if matugen must go).
- Do the probe + decision in Rust from one `--dry-run --json hex` call per scheme (two calls only for smart: one
  smart probe, one with the resolved scheme), parse JSON with serde, compute tokens, repaint.
- Do tacky-borders/komorebi rewriting in Rust (same regexes) and `komorebic border-colour` via
  `std::process::Command` with `CREATE_NO_WINDOW`; or keep calling apply.ps1 for those side effects only.
- Persist scheme/mode in the settings file (FrameWelcome.md, ThemeSettings).

## 4. Schemes offered (guide and launcher)
`scheme-smart` (Smart, default), `scheme-tonal-spot` (Tonal), `scheme-vibrant` (Vibrant), `scheme-expressive`
(Expressive), `scheme-fidelity` (Fidelity), `scheme-monochrome` (Mono). Modes `dark` (glyph `dark_mode` U+E51C),
`light` (`light_mode` U+E518).

## 5. Fonts

| family | file (per-user install) | axes (min/default/max) |
|---|---|---|
| Rubik | `%LOCALAPPDATA%\Microsoft\Windows\Fonts\Rubik-VariableFont_wght.ttf` (359 804 B) | wght 300/**300**/900 |
| Material Symbols Rounded | `%LOCALAPPDATA%\Microsoft\Windows\Fonts\MaterialSymbolsRounded.ttf` (15 235 612 B) | FILL 0/0/1, GRAD -50/0/200, opsz 20/24/48, wght 100/400/700 |

Registered in `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts` as `Rubik (TrueType)` and
`Material Symbols Rounded (TrueType)` -> full path.

**Pitfall:** Rubik's default instance is wght **300** (Light). Qt picks the named instance for weight 400/600/700.
In DirectWrite, request weight 400 through the system font collection (named instances are enumerated as faces on
Win10 1709+) or create the face with explicit axis values (`IDWriteFontFace5`, `DWRITE_FONT_AXIS_VALUE wght=400`);
don't just load the file and use its default instance. For Material Symbols use wght 400, FILL 0, GRAD 0,
opsz 24 (Qt does not set opsz automatically; ambiguous whether Qt applies opsz=size - YASB sets no variableAxes, so
the default 24 is assumed). Icons can be drawn by codepoint (preferred) or by ligature name (DirectWrite applies
`liga` by default).

### install-fonts.ps1 (run by the welcome guide)
- Downloads, pinned to commits and SHA-256-checked:
  - Rubik: `https://raw.githubusercontent.com/google/fonts/e09ebe46ba39be6077deb3fe9a866fce278bb9f8/ofl/rubik/Rubik%5Bwght%5D.ttf`
    sha256 `1B3A7437BA2AF80E465E773ED60C5036D1BA6ACE492D89046DBCF18FB31E4E88`
  - Material Symbols Rounded: `https://raw.githubusercontent.com/google/material-design-icons/10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7/variablefont/MaterialSymbolsRounded%5BFILL,GRAD,opsz,wght%5D.ttf`
    sha256 `7E74E36533CCEE12C2B81E75BFCF3CCF123D3BB7E7E46D65D94445F23DB0C97C`
- Skips families already in `InstalledFontCollection`. Downloads to `%TEMP%`, verifies hash (mismatch -> delete,
  throw), moves to `%LOCALAPPDATA%\Microsoft\Windows\Fonts\<File>`, writes the HKCU Fonts value, `AddFontResource`
  (0 -> throw), then broadcasts `WM_FONTCHANGE` (`SendMessageTimeout(HWND_BROADCAST, 0x1D, 0, 0, SMTO_ABORTIFHUNG,
  5000)`). Prints the number installed (JSON number).
- Native: same steps with `reqwest`/WinHTTP + `sha2`; or embed both fonts in the exe and load them with a private
  DirectWrite font collection (`IDWriteFactory5::CreateInMemoryFontFileLoader`) - no install needed at all, which
  removes the whole "installing fonts" phase.

## 6. Ambiguities
- Exact Qt rounding of hsla/darker (16-bit internal) vs. an f32 implementation: expect +-1 per channel.
- Whether YASB applied any `opsz` for the icon font.
