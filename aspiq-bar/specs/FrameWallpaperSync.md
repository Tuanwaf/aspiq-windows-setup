# FrameWallpaperSync - recolour the theme when the wallpaper changes

Sources: `widgets/FrameWallpaperSync/FrameWallpaperSync.qml`, `widgets/FrameWallpaperSync/wallpaper-watch.ps1`,
`matugen/apply.ps1` (see Theme.md), `widgets/FrameWelcome/ThemeSettings.qml`.

## 1. Purpose / placement
Invisible service widget in frame-top's center slot (`implicitWidth/Height 0`, draws nothing, takes no room).
Keeps the theme in the wallpaper's colours: whenever Windows' wallpaper path changes (Wallpaper Engine also sets it,
as a snapshot picture of what it shows), it runs `matugen/apply.ps1`, which regenerates `themes/matugen.qml`
(and tacky-borders / komorebi border colours); YASB hot-swaps the theme.
Only the instance on the **primary screen** (`Qt.application.screens[0].name === bar.screenName`) runs.

## 2. Visual layout
None. (Side effect: every bar, panel and menu repaints with new theme tokens. The swap is instant - no colour
transition animation in YASB.)

## 3. Panels
None.

## 4. Interactions / hotkeys
None. Indirect triggers: Wallpaper Engine changing wallpaper, Windows personalisation, FrameWallpapers (folders mode),
anything writing `HKCU\Control Panel\Desktop\WallPaper`.

## 5. Data sources and logic
### 5.1 wallpaper-watch.ps1 (one long-running process for YASB's lifetime)
Command: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <dir>/wallpaper-watch.ps1`,
read line by line (`format: "lines"`, UTF-8).
```
key = HKCU\Control Panel\Desktop (opened read-only)
last = null
loop:
  now = key.GetValue("WallPaper") as string
  if now != last: last = now; print now; flush
  RegNotifyChangeKeyValue(key, bWatchSubtree=false, REG_NOTIFY_CHANGE_LAST_SET (4), hEvent=NULL, async=false)
      // blocks until any value under the key is set; on error: Sleep 5 s
```
So it prints the current path once at start, then once per change of the `WallPaper` value (other values set under
the key wake it but print nothing). Zero CPU between changes.

### 5.2 QML side
```
on each line: path = trim(line)
  if path != "" && path != sync.wallpaper:
      sync.wallpaper = path
      generate.run():  powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <yasb>/matugen/apply.ps1
                       -Scheme <ThemeSettings.scheme> -Mode <ThemeSettings.schemeMode>
```
- `sync.wallpaper` starts "", so **every YASB start recolours once** from the current wallpaper.
- apply.ps1 without `-Image` reads the registry path itself.
- Errors only log (`The wallpaper watch stopped`, `matugen failed`). If the watcher process dies it is not restarted.
- If a new change arrives while the previous apply.ps1 still runs, `generate.run()` is called again on the same
  Process object - YASB's behaviour (restart vs. ignore) is unknown/ambiguous. Native: serialize; if a run is in
  flight, remember the latest path and run once more afterwards.
- Wallpaper Engine specifics: WE writes a JPEG snapshot and points the registry at it, e.g.
  `C:\Users\Aspiq\AppData\Roaming\Microsoft\Windows\Themes\WallpaperEngineOverride_randomOVKVIX.jpg`; the random
  suffix changes per wallpaper so the path comparison detects each change. This happens roughly 6 s after a
  wallpaper is opened (per apply.ps1's comment) - hence FrameWallpapers' immediate `-Image` recolour.
  For video wallpapers the snapshot is a frame of the video.

### 5.3 Native Rust equivalent
- A worker thread: `RegOpenKeyExW(HKEY_CURRENT_USER, "Control Panel\\Desktop", KEY_NOTIFY | KEY_QUERY_VALUE)`,
  read `WallPaper` (`RegGetValueW`, REG_SZ), then loop on
  `RegNotifyChangeKeyValue(key, FALSE, REG_NOTIFY_CHANGE_LAST_SET, event, TRUE)` + `WaitForMultipleObjects(event,
  quit_event)`; on wake re-read and compare; post a message to the UI thread when it changed.
  Alternative/extra signal: top-level windows receive `WM_SETTINGCHANGE` with `wParam = SPI_SETDESKWALLPAPER`
  (not always sent by WE - keep the registry watch as the source of truth).
- On change: debounce ~300 ms, then run the recolour pipeline (Theme.md: matugen `--json` -> tokens -> repaint;
  plus the tacky-borders/komorebi side effects or `apply.ps1` for them) on a background thread; apply tokens on the UI
  thread.
- Primary-only: run one watcher per process, not per bar.

## 6. Persisted settings
Reads `scheme` (default `scheme-smart`) and `schemeMode` (default `dark`) from ThemeSettings
(`%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameWelcome\settings.json`). Writes nothing itself; apply.ps1
writes `themes/matugen.qml`, `matugen/tacky-colors.txt`, `%TEMP%\yasbelestia-matugen.toml`, tacky-borders'
`config.yaml`, `komorebi.json`.

## 7. Edge cases
- Empty `WallPaper` value (solid colour background) -> line ignored, theme unchanged.
- Same path re-set (e.g. Windows re-applies) -> ignored (compared with last path both in the script and in QML).
- Two successive changes within one apply run -> see 5.2 ambiguity.
- matugen missing -> apply.ps1 fails, theme stays.
- With YASB replaced by the native bar, make sure YASB's own watcher is not also running (double recolour /
  file write races on matugen.qml).
