# FrameDashboard, tab 1 "Media" (MediaPage.qml + lyrics engine in FrameDashboard.qml)

Sources: `widgets\FrameDashboard\MediaPage.qml` (564 lines); lyrics fetch/parse/karaoke in `FrameDashboard.qml`
lines 288-460. Tokens and helpers are defined in `FrameDashboard.md`. Base Label = Rubik 12 px `text`, elide right.
Control = a Material Symbols icon text, default **18 px**, **padding 4**, colour `text` if enabled else `textTertiary`,
pointer cursor, click → action.

## 1. Layout
```
RowLayout (spacing 24)
├─ Cover + visualizer (260 × 260, vertically centred)
├─ Track column (preferredWidth 300, fillWidth, fillHeight, rightMargin 8)
└─ Lyrics card (300 × 300, fillHeight)
```
Implicit width ≈ 260 + 24 + 308 + 24 + 300 = **916**; height = **300** (lyrics card).
Reference (old): `.github\screenshots\media.png`.

## 2. Cover with radial visualizer
- Area: `coverSize 176`, `reach 36`, `bands 64`. Size = 176 + 2·(36+6) = **260** square.
- `AudioLevels` with 64 bands runs only while `panel.visible && currentTab === 1`.
- 64 bars. Bar *i*: width **4**, height `4 + level[i]*36` (4 to 40 px), radius 2, colour `accent`, **opacity 0.75**. Its base sits
  **6 px** outside the cover edge (radius 88 + 6 = 94 from the centre) and it grows outward. It is rotated about the cover centre by
  `i * 360/64` = 5.625° steps, with i=0 at 12 o'clock going clockwise. The QML rect is at x = centre-2, y = centre-88-6-h, rotation origin = the centre.
  Native: for each band, draw a rounded rect in a rotated transform. The levels are smoothed by the service (attack/decay), not by the UI.
- Cover: a **176** px circle. The image is decoded at 440×440, cover-cropped, circle-masked. The placeholder is a `card`-coloured circle with
  `music_note` **56 px** `textTertiary`.
- No interaction on the cover.

## 3. Track column (vertically centred by fill spacers top and bottom; spacing 4)
1. **Source + pin row** (visible if `player.available`, spacing 8, bottomMargin **10**):
   - Source pill: height **28**, radius 14, colour `card`, width = content + 20. Content row (spacing 6) is centred:
     the app's window icon (16×16, decoded at 32) if found via WindowList (a window whose process name equals `player.process`,
     case-insensitive), else `music_note` 16 px `textSecondary`; then the name = `player.appName || player.process` without `.exe`,
     12 px `textSecondary`.
   - Spacer.
   - Pin pill: height **28**, radius 14, width = content + 20. Colour: pinned → `accent`; hovered → `hover`; else `card`.
     Content row (spacing 4): `push_pin` **15 px** + `"Pinned"`/`"Pin"` 12 px weight 600; both `textOnAccent` when pinned
     else `textSecondary`. Pointer cursor. Click → `togglePin()` (flips `mediaPinned` in settings.json; the mini island
     shows after the dashboard closes, see FrameDashboard.md §7).
2. **Title**: `player.title` or `"Nothing playing"`, **24 px weight 700**, `text`, word-wrap, **max 2 lines**, elide.
3. **Artist** (if available): topMargin 2, **14 px weight 600**, `accent`.
4. **Album** (if available and non-empty): 12 px `textSecondary`.
5. **Seek bar**: topMargin **16**, height **16** (the hit area), full width. Enabled iff `available && canSeek && duration > 0`.
   - Track: height **4**, radius 2, `hover`, vertically centred. Fill: width = `w * fraction`, `accent`.
   - Knob: a **12 px** circle `accent` at `x = (w - 12) * fraction`, visible only when enabled.
   - `fraction` = the drag fraction while the mouse is pressed, else `min(1, position/duration)`.
   - Press/drag: `fraction = clamp(mouseX / w, 0, 1)` (live preview; the times below follow it). Release → `seek(fraction*duration)`.
     Pointer cursor. Note that when disabled the MouseArea still exists, but the Item's `enabled: false` disables it.
6. Times row: left = `timeText(fraction*duration)`, right = `timeText(duration)`, both **11 px** `textTertiary`.
7. **Controls row**: topMargin 6, centred, spacing **18**, enabled = `available`:
   - `shuffle` **15 px**: enabled = `canShuffle`; colour `accent` if `shuffle` is on, else `textSecondary` if enabled, else `textTertiary`
     → `toggleShuffle()`.
   - `skip_previous` 18 px (`text`/`textTertiary`) → `previous()`.
   - Play button: a **48 px circle** (radius 24) in `accent`, **opacity 0.5** if `!canPlayPause`. It contains a Control
     `pause`/`play_arrow` **20 px** `textOnAccent` → `playPause()`. Only the glyph is the tap target, not the whole circle; a
     native port may make the whole circle clickable.
   - `skip_next` 18 px → `next()`.
   - `repeat_one` if `repeat === "track"` else `repeat`, **15 px**: enabled = `canRepeat`; `accent` if `repeat !== "none"`,
     else `textSecondary`/`textTertiary` → `cycleRepeat()`.

## 4. Lyrics card
- Card (colour `card`, radius 18), implicit **300×300**, fills the height, clips.
- A Flickable with **12** margins inside the card. `topMargin = bottomMargin = height/2`, so the first and last lines can sit in the middle.
  `boundsBehavior: StopAtBounds`. The mouse wheel and drag scroll it (Qt default).
- Column of lines, spacing **14**. Each line is centred with width `columnWidth / 1.15` (so the 1.15× scaled current line fits),
  word-wrapped, centred, **16 px**, weight **700 if current else 500**. The text is `"♪"` when the line is empty.
- Per line (index *i*, `lyricIndex` = current line):
  - `synced` = time ≥ 0; `current` = i == lyricIndex; `distance` = |i - lyricIndex| if synced and lyricIndex ≥ 0, else 0.
  - Colour: past synced lines (i < lyricIndex) `textTertiary`; others `textSecondary`.
  - The current line is rich text **karaoke**: chars `[0, floor(c))` in `accent`; the char at `floor(c)` is in
    `tint(dim, alpha(accent, frac(c)))` (a dim → accent blend by the fractional part); the rest is in `dim` = `text` α**0.3**.
  - Scale: current **1.15**; distance 0 (unsynced) **1.0**; others **0.9**. Animated **500 ms spatial**, about the centre.
  - Opacity: current or distance 0 → 1; else `max(0.15, 0.6 - (distance-1)*0.15)`, so 0.6, 0.45, 0.3, 0.15…
    Animated **400 ms fadeIn**.
  - Effects (only for synced lines with distance ≤ 3):
    - Non-current: Gaussian blur `min(1, distance*0.3)` × blurMax 12, so ≈ **3.6 / 7.2 / 10.8 px** for d = 1/2/3.
    - Current: a glow (shadow with offset 0) in `accent`, blur 0.6 × 12 ≈ **7 px**, opacity `0.2 + 0.5*beat`, where
      `beat` = the mean of the first 6 visualizer levels (bass, 0..1). So it pulses with the music.
    - Lines with d > 3 have no effect (only the low opacity).
  - Click a synced line (if `canSeek`) → `seek(line.time)`.
- Auto-scroll: whenever `lyricIndex` changes, animate `contentY` over **650 ms spatial** to centre that line:
  `to = clamp(item.y + item.h/2 - viewH/2, -topMargin, contentH - viewH + bottomMargin)`; with no current line, to `-topMargin`
  (the top). When lyrics change: stop and jump to the top. A manual scroll is overridden at the next line change.
- Empty state (no lyrics) shows centred, 12 px `textTertiary`: `"Looking for lyrics…"` (loading) / `"No lyrics found"` (available)
  / `"Nothing playing"`.

## 5. Lyrics engine (FrameDashboard.qml)
### Fetch (`fetchLyrics`)
- Called on every dashboard open and on `player.titleChanged` **while the panel is visible**. A track change while closed is
  fetched at the next open.
- key = `"artist|title"` (empty if unavailable or no title). If it is the same as the last key, do nothing. Else clear lyrics.
  If the key is empty → state `none`. Otherwise state `loading` and
  `GET https://lrclib.net/api/search?track_name=<urlenc title>&artist_name=<urlenc artist>`.
- Results that arrive after another key was requested are ignored.
- Choose: sort by (has `syncedLyrics` first), then by `|result.duration - player.duration|` ascending (if the duration is known).
  Take the first with synced or plain lyrics. Synced → `parseLrc`; plain → each line `{time:-1, text: trimmed, marks:[]}`.
  state = `ready` if lines exist, else `none`.
- Native: an HTTP client on a worker thread; consider a User-Agent per lrclib's guidelines (YASB sends Qt's default).

### parseLrc
- For each raw line: body = the raw line with all `[...]` tags removed. The word tags `<mm:ss.xx>` become marks
  `{time, offset}` (offset = the char index in the cleaned text where the tag was). The text is trimmed (leading and trailing whitespace)
  and the offsets are shifted and clamped to `[0, len]`.
- Every `[mm:ss(.xx)]` tag on the raw line emits a line `{time, text, marks}`, so repeated tags duplicate the line.
- Sort by time. Lines with no time tag are dropped (lines whose only tags are like `[ar:…]` produce nothing, because the regex needs digits).

### Playhead clock
- `anchor(pos)`: `anchorPosition = pos`, `anchorTime = now_ms`, `playhead = pos`.
- `estimate()` = playing ? `anchorPosition + (now - anchorTime)/1000` : `anchorPosition`.
- Re-anchor on title change and playing change. On a position update, re-anchor only if not playing or
  `|pos - estimate()| > 1.5 s` (`resyncThreshold`). This hides the GSMTC position lag.
- While visible, on the Media tab and playing, a 33 ms timer sets `playhead = estimate()`.
- `lyricTime = playhead - 0.35` (`lyricsDelay`).
- `lyricIndex` = the last line with `0 ≤ time ≤ lyricTime`, scanning in order and stopping at the first unsynced or future line. It is -1 for
  unsynced lyrics.

### sungChars(index, at) → fractional char count
- Unsynced or missing → 0.
- With word marks: for each mark m (with next n) where `at ≥ m.time`: `end = n ? n.offset : len`;
  `span = n ? max(0.05, n.time - m.time) : max(0.3, (end - m.offset)*0.11)`;
  `chars = m.offset + (end - m.offset) * min(1, (at - m.time)/span)`.
- Without marks: `gap = next synced line's time - time` (or 4 s); `span = max(0.6, min(gap*0.9, len*0.11))`;
  `chars = len * clamp((at - time)/span, 0, 1)`. `charSeconds = 0.11`.

## 6. Data and native notes
- NowPlaying fields used: `available, title, artist, albumTitle, thumbnail, playing, position, duration, canSeek,
  canPlayPause, canPrevious, canNext, canShuffle, canRepeat, shuffle, repeat ("none"|"track"|presumably "list"),
  appName, process`; methods `playPause, previous, next, seek(seconds), toggleShuffle, cycleRepeat`.
  See FrameDashboard.md §8 for the GSMTC mapping. The 64-band `AudioLevels` uses WASAPI loopback + FFT (§8 there).
- Position updates come every 1000 ms while the panel or island is open (30 s otherwise).

## 7. Gotchas
- The karaoke needs **per-character colouring with partial alpha** on the edge char, plus blur and glow effects on text. In D2D:
  render each line to a bitmap (or a command list) and apply `CLSID_D2D1GaussianBlur` / `CLSID_D2D1Shadow`. Use
  `IDWriteTextLayout::SetDrawingEffect` ranges (or three brushes) for the colours. The scale animation applies to the effected bitmap.
- Line heights change with the scale only visually (QML `scale` doesn't affect layout), so the column positions are static.
- Long lines wrap. Measure the wrapped height at width `colW/1.15`.
- When nothing is playing, the visualizer still runs while the tab is visible (bars stay at the 4 px minimum).
- The pin pill is the only way to toggle the mini island; there is no hotkey.
