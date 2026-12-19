# FrameNotes: reimplementation spec

Sources: `C:\Users\Aspiq\.config\yasb\widgets\FrameNotes\FrameNotes.qml` (708 lines), `NotesStore.qml` (singleton, amnweb.notes addon), `TodoStore.qml` (singleton, amnweb.todo addon), `qmldir`. Drawer host: `layouts\FrameDrawer.qml` (specced elsewhere; the values it uses are repeated here because Notes depends on them).
YASB helpers: `FileStore` and `DataFolder` (`core/utils/file_store.pyc`, `core/qml/Yasb/Common/DataFolder.qml`), `Notifier` (`core/utils/notifier.pyc` -> `core/app/windows/toast.pyc`).

---

## 1. Purpose and placement

- Notes and a to-do list in a drawer that grows **down out of the right end of the top border bar** (`frame-top`, edge top, thickness **10**, `widgets.right: [FrameNotes]`).
- Nothing is drawn on the bar. The widget is an invisible hover stretch: `implicitWidth = hoverLength = 160`, `implicitHeight = bar.height` (10). Hovering it opens the drawer (hover-open, unpinned). The right slot's exact x position depends on frame.qml's `padding: 12` / slot layout (frame spec) — the stretch is the last 160 px of the right slot, i.e. presumably ending 12 px before the bar's right end; verify against the frame spec.
- Not embedded by other widgets. The TodoStore also raises a daily Windows toast (see 5.3).

## 2. Visual style tokens

| property | value |
|---|---|
| panelWidth | **360** (content width) |
| listMaxHeight | **420** |
| noteDateFormat | `"d MMM, HH:mm"` (Qt format; e.g. "19 Dec, 16:05") |
| dueFormat | `"ddd, d MMM"` (e.g. "Mon, 22 Dec") |
| cardColor | `colors.card` |
| textColor | `colors.text` |
| secondaryColor | `colors.textSecondary` (text @0.78) |
| tertiaryColor | `colors.textTertiary` (text @0.58) |
| accentColor | `colors.accent` (= text colour, opaque) |
| textOnAccentColor | `colors.textOnAccent` (= background colour) |
| hoverColor | `colors.hover` (text @0.10) |
| highColor | `colors.critical` `#ffb4ab` |
| lowColor | `colors.warning` `#eccf79` |
| font | Rubik 12 px normal |
| smallFont | Rubik 11 px |
| iconFont | Material Symbols Rounded, **18 px**, weight default 400 |

The Qt Quick Controls style is FluentWinUI3, but every control here replaces its background, so no Fluent chrome is visible except the text cursor/selection (selection colour = Fluent accent; ambiguous — use `accent` @ ~0.35 or system highlight).

### Sub-controls

**IconButton** = a bare glyph `Text` (no background): `iconFont` 18 px; colour `accent` when hovered else `secondary` (some instances override the colour — then hover does NOT change it, because the override replaces the binding); pointing-hand cursor; tap => clicked. Hit box = glyph box (~18x18).

**Chip** (pill): width `label.implicitWidth + 20`, height **28**, radius **14**; colour: `on` => `accent`; hovered => `hover`; else `card`. Label centred, `smallFont` 11 px, colour `textOnAccent` if on else `text`. Pointing hand. Tap => clicked.

**Field** (new note / new task input, Qt `TextField`): padding left **12**, right **12**, top **10**, bottom **10**, all insets 0; text colour `text`; placeholder colour `secondary`; font 12 px; background Rectangle radius **12**, colour `card` (no border, no focus ring). Height ≈ 12-px Rubik line (~15) + 20 = ~35 px. Pressing it calls `drawer.open(true)` (pin) and focuses it.

## 3. The drawer (FrameDrawer) and its contents

### 3.1 Drawer geometry/behaviour (values as used by FrameNotes)
- `align: "end"`, `endMargin 40`, `fillet 18`, `cornerRadius 24`, `padding 16`, `panelColor = bar.color` (`colors.background`), soft shadow (MultiEffect: black, opacity 0.5, blur 0.8, blurMax 24).
- Content = an Item with width **360**, height = column implicit height. Panel length (along bar) = 360 + 2*16 = **392**; depth = content height + 32.
- Window placement (top edge): `along = ceil(392 + 2*18) = 428`, `across = ceil(depth * 1.15)`; `start = barLength - 40 + 18 - 428`. Window x = bar origin x + start, y = bar bottom. Panel body occupies x ∈ [start+18, start+18+392], i.e. its right edge sits **40 px** before the bar's right end. Fillet curves (r 18) flare into the bar at both ends; far corners radius 24.
- Window re-placed whenever content length/depth change (switching tabs, adding rows resizes the window live, no animation of the size change).
- Open animation: `reveal` 0->1 over **450 ms**, bezier `[0.38, 1.21, 0.22, 1]` (overshoots); contents opacity 0->1 over **220 ms** `[0.2, 0, 0, 1]`. Contents sit at the panel's far (bottom) edge, so they slide down out of the bar as it grows (clipped).
- Close: reveal ->0 over **247.5 ms** (450*0.55) `[0.05, 0.7, 0.1, 1]`; opacity ->0 over **132 ms** (220*0.6) same curve; then 2 frames later the window hides.
- Hover-open (`open(false)`): window `WindowDoesNotAcceptFocus`, focus stays with the foreground app. Closes **80 ms** after nothing holds it. Holders: `keepOpen` (= the 160-px stretch hovered), pointer on the panel (full-size panel shape + **16 px** margin, tracked even while it is still growing), `barHolds` (pointer on the top bar within the panel's along-range ± 16 px, and this drawer was the bar's `lastOpened`). Once closing starts, coming back does not reopen it except via the hover stretch.
- Pinned (`open(true)`): triggered by pressing any text field. Window becomes focusable, is activated, content gets focus. Pinned drawer ignores hover-out; closes on **Escape** (reaches holder) or when the window **loses activation** (click elsewhere), or a press inside the drawer window but outside the panel body.
- When the drawer hides (`shown` false) `pickingUid` is reset to "" (calendar closes). Tab and showDone persist while YASB runs.

### 3.2 Content layout: ColumnLayout, width 360, spacing **10**

1. **Tab row** RowLayout spacing **6**: two equal-width tabs (fill width each => (360-6)/2 = 177 px):
   - Rectangle height **36**, radius **18**; colour: current => `accent`; hovered => `hover`; else `card`. Pointing hand.
   - Centred Row spacing **6**: glyph (`iconFont` 18 px) + label `"<name>  <count>"` (**two spaces**), font 12 px, colour `textOnAccent` when current else `text`, label vertically centred.
   - Tab 0: glyph `sticky_note_2`, "Notes", count = `NotesStore.count`. Tab 1: glyph `checklist`, "Tasks", count = `TodoStore.openCount` (open tasks only).
   - Tap => `tab = index`, `pickingUid = ""`.
2. **Field** (fill width), visible when `pickingUid === ""`; placeholder `"New note…"` / `"New task…"` (Unicode ellipsis U+2026). Enter (`accepted`): ignore if trimmed empty; else `NotesStore.add(trim)` or `TodoStore.add(trim)`; clear field (focus remains).
3. **Notes list** (visible on tab 0): ListView, fill width, height `min(contentHeight, 420)`, clip, spacing **6**, flick/wheel scroll, no scrollbar. See 3.3.
4. **Tasks list** (visible on tab 1 and not picking): ListView, same sizing, spacing **6**, model = open tasks, sectioned by `group`, footer with done tasks. See 3.4.
5. **Due-date picker** (visible on tab 1 while `pickingUid != ""`), replaces the field and task list. See 3.5.

### 3.3 Note card
Rectangle, width = list width (360), height `noteText.implicitHeight + noteDate.implicitHeight + 10`, radius **12**, colour `card`, border **1 px `accent` if pinned**, else none.
- **noteText** (`TextArea`, multi-line, editable in place): anchored left = card left, right = buttons row left, top = card top. Padding left **12**, right **8**, top **10**, bottom **4**; insets 0; no background; colour `text`; 12 px; wrap at word boundaries (`TextEdit.Wrap` = wrap anywhere if needed).
- **noteDate**: below noteText, left margin **12**, `Qt.formatDateTime(updated, "d MMM, HH:mm")`, `smallFont` 11 px, `tertiary`.
- **Buttons** Row: right margin **10**, top margin **8**, spacing **4**: `content_copy` (copy note text to clipboard), `push_pin` (colour `accent` if pinned else `secondary` — fixed, no hover change), `delete` (remove note). 3 x ~18 px + 8 = ~62 px wide.
- Pinned notes are first, then unpinned newest-created first (new notes inserted at index `pinnedCount`).

### 3.4 Task list
**Section header** (one per group change, groups in order overdue, today, upcoming, none): Text with padding top **6**, bottom **2**, left **4**; `smallFont` 11 px; colour `critical` for "Overdue" else `secondary`; titles "Overdue", "Today", "Upcoming", "No date".

**Task card** (same component for open and done):
- width = parent width; height = `max(taskText.implicitHeight + (due ? dueRow.implicitHeight : 0), 28) + 12`; radius **12**; colour `card`; opacity **0.6** if done.
- **Priority stripe** (if priority > 0 and not done): x **0**, width **3**, height `card.height - 16`, vertically centred, radius **1.5**, colour `critical` (priority 2 / high) or `warning` (priority 1 / low). It sits on the card's left edge inside the rounded corner area.
- **Check** IconButton: left margin **10**, vertically centred; glyph `check_circle` (done, colour `accent`) or `radio_button_unchecked` (open, colour `secondary`); colour fixed (no hover change). Tap => `TodoStore.setDone(uid, !done)`.
- **taskText** (single-line `TextField`): left = check right + **4**, right = buttons left, top = card top + **6**; padding left **6**, right **6**, top **4**, bottom **2**; insets 0; no background; colour `text`; Rubik 12 px; **strikeout when done**; read-only when done.
- **Due row** (if `due != ""`): below taskText, left = taskText.left + **6**, spacing **4**: glyph `event` (Material Symbols, **13 px**) + label `dueLabel(due)` (`smallFont` 11 px); both tinted: overdue => `critical`, today => `accent`, else `secondary`. Note: for done tasks group is "done" so tint is `secondary`.
- **Buttons** Row: right margin **10**, vertically centred, spacing **4**:
  - `flag` (hidden when done): colour high => `critical`, low => `warning`, none => `secondary`; tap cycles priority `(p + 1) % 3` (none -> low -> high -> none).
  - `calendar_month` (hidden when done): colour `accent` if a due date is set else `secondary`; tap => open picker for this task (`pickerMonth` = due date's month or current month).
  - `delete`: tap => `TodoStore.remove(uid)`.

`dueLabel(due)`: "" => ""; today => "Today"; tomorrow => "Tomorrow"; yesterday => "Yesterday"; else `ddd, d MMM`.

**Footer** (Column, width = list width, topPadding **10**, spacing **6**):
- Row spacing **6**, visible if `doneCount > 0`: Chip "Done (`n`)" (`on = showDone`; tap toggles `showDone`); Chip "Clear" (visible only when showDone; tap => `TodoStore.clearDone()`).
- If showDone: done task cards (in completion order) below.
- Note the footer is inside the ListView, so it counts toward the 420-px max height and scrolls with the list.

### 3.5 Due-date picker
ColumnLayout fill width, spacing **8**:
1. RowLayout: IconButton `arrow_back` (=> `pickingUid = ""`); text "Due date for `<task text>`" (12 px, `text`, plain, elide right, fill).
2. Flow (wrapping row) spacing **6** of Chips: "Today" (today), "Tomorrow", "Next week" (= now + 7*86400000 ms, as a date key), "No date" (clears). Each => `setDue(key)` which sets the date and closes the picker.
3. Calendar card: Rectangle fill width, height `calendar.implicitHeight + 20`, radius **12**, colour `card`; inner ColumnLayout margins **10**, spacing **4**:
   - Header RowLayout: `chevron_left` IconButton (previous month), centred month title `Qt.formatDate(pickerMonth, "MMMM yyyy")` (12 px, `text`, fill), `chevron_right` (next month).
   - `DayOfWeekRow` (Qt Quick Controls) with the system locale: short day names (`locale.dayName(d, ShortFormat)`, e.g. "Mon"), centred, `smallFont` 11 px, `tertiary`. First day of week from the system locale.
   - `MonthGrid`: 6 rows x 7 columns (Qt always shows 6 weeks incl. adjacent-month days), fill width (340 px => ~48.6 px per column), delegate implicit size **30x30**: centred circle **30x30** radius **15**; colour: selected (the task's current due date) => `accent`; hovered => `hover`; else transparent; **1 px `accent` border on today** when not selected. Day number centred, `smallFont`; colour `textOnAccent` if selected, `text` if in the shown month, else `tertiary`. Tap any cell (including adjacent-month days) => `setDue(that date)`. MonthGrid's own row/column spacing comes from the Fluent style default (ambiguous; Qt default `spacing` for MonthGrid is 6 in most styles — verify visually).

## 4. Interactions (complete)

| Target | Action | Effect |
|---|---|---|
| Top-bar stretch (160 px) | hover | open drawer unpinned |
| anywhere | pointer leaves stretch + panel + bar range | close after 80 ms (unpinned only) |
| Tab | click | switch tab, close picker |
| Field | press | pin drawer (focusable, activate), focus field |
| Field | Enter | add note/task (trimmed), clear field |
| Note text | press | pin + focus; then free multi-line editing (Enter = newline) |
| Note text | every text change | `NotesStore.update(uid, text)` (also sets `updated = now`), save debounced 500 ms |
| Note text | editing finished (focus lost) | if trimmed text empty => note removed |
| Note copy | click | copy note text to clipboard |
| Note pin | click | toggle pin; pinned moves to index 0; unpinned moves to just below pinned |
| Note delete | click | remove immediately (no confirm, no undo) |
| Task check | click | toggle done (done => append to done list; reopen => top of its group) |
| Task text | press (open tasks) | pin + focus; single-line editing |
| Task text | Enter / focus loss (`editingFinished`) | empty => remove task; else set trimmed text |
| Task text | Escape | revert text to stored value, drop focus (Escape consumed: drawer stays open) |
| Flag | click | cycle priority none/low/high |
| Calendar icon | click | open picker for that task |
| Task delete | click | remove |
| Done chip / Clear chip | click | toggle done list / delete all done tasks |
| Picker back arrow | click | close picker |
| Quick-date chips / day cell | click | set due date, close picker |
| Month chevrons | click | previous/next month |
| Lists | wheel / drag | scroll (ListView flick, overshoot per Qt default "DragAndOvershootBounds" — ambiguous; not StopAtBounds) |
| Pinned drawer | Escape (when not consumed by task text) | close |
| Pinned drawer | click outside / window deactivation | close |

Hover cursors: pointing hand on tabs, chips, icon buttons, calendar days; I-beam on text fields.

## 5. Data and persistence

### 5.1 Files
- Data folder: `FileStore.dataPath(DataFolder, name)` => `%LOCALAPPDATA%\YASB\data\<configId>\<widgetFolder>\<name>`, configId from `~\.config\yasb\manifest.json` `"id"` = **`ashbornxs.yasbelestia`**. Because NotesStore/TodoStore files live in `widgets\FrameNotes\`, the paths are:
  - `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameNotes\notes.json`
  - `%LOCALAPPDATA%\YASB\data\ashbornxs.yasbelestia\FrameNotes\todo.json`
  - (Neither exists yet on this PC as of 2026-12-19 — the user has no notes/tasks.) Compare `FrameWelcome\settings.json` in the same tree, which does exist.
- One-time migration (FrameNotes `Component.onCompleted`): if `%LOCALAPPDATA%\YASB\amnweb.notes.json` / `amnweb.todo.json` exist and the new file doesn't, copy content over then delete the old files via `powershell Remove-Item`.
- `FileStore.read`: UTF-8 (BOM tolerated, `utf-8-sig`), "" if missing/unreadable. `FileStore.write`: atomic (write `<name>.tmp` then replace), creates folders, UTF-8.
- **Native port recommendation:** read/write the exact same files and schema so the user keeps their data and can switch back to YASB.

### 5.2 Schemas
`notes.json` (`JSON.stringify(..., null, 2)`):
```json
{ "version": 1, "notes": [ { "uid": "m4x...ab12cd", "text": "...", "created": 1797668307792, "updated": 1797668307792, "pinned": false } ] }
```
- Order in file = display order (pinned first, then newest first). `created`/`updated` = ms since epoch (JS numbers). `uid` = `Date.now().toString(36) + Math.random().toString(36).slice(2, 8)`.

`todo.json`:
```json
{ "version": 1, "tasks": [ { "uid": "...", "text": "...", "done": false, "due": "2026-12-22", "priority": 0, "created": 1797668307792, "reminded": "2026-12-19" } ] }
```
- Open tasks first (display order), then done tasks (completion order). `due` = `"yyyy-MM-dd"` (local date) or `""`; `priority` 0 none / 1 low / 2 high; `reminded` = date key of the last reminder (or `""`).
- Load: parse error or non-array `notes`/`tasks` => sets error, **never overwrites the file** (`_readFailed`), lists stay empty. Empty file + existing in-memory data => save.
- Save: debounced **500 ms** after each change (restart timer); flushed on app quit.

### 5.3 Ordering / grouping rules (TodoStore)
- `groupOf(due)`: "" => none; `due < today` (string compare) => overdue; `== today` => today; else upcoming. Group order: overdue, today, upcoming, none.
- Insert position `_openIndex(row, top)`: after all tasks of lower-ranked groups; within the same group either at the top (`top = true`, used when re-opening a done task) or ordered by `created` descending (newest first). Load rebuilds open tasks with this rule (so file order of open tasks is not trusted).
- `add(text)`: due "", priority 0, created now, `reminded = today` (no reminder for a task created today). Goes to "No date" group.
- `setDue`: also sets `reminded = today` (so changing the date today won't trigger today's toast), regroups and moves the row.
- `setDone(true)`: move to end of done list (group "done"); `setDone(false)`: insert at top of its group.
- A 60 000 ms clock (`_tick`): on date change, regroup all open tasks. Then **reminder toast**: for open tasks with `reminded != today` and `due == today or tomorrow`, collect them, mark `reminded = today`, and if any, show **one** Windows toast via `Notifier.toast(title, text)` and save. Also runs on `use()` (startup).
  - Names sorted by priority desc (stable). `lines(list)`: ≤4 items => all; else first 3 + "and N more" (N = len-3).
  - Only today: title "Due today" (1) or "N tasks due today"; text = lines joined "\n".
  - Only tomorrow: "Due tomorrow" / "N tasks due tomorrow"; same text rule.
  - Both: title "Due today and tomorrow"; text "Today: a, b, c\nTomorrow: d, e" (full lists, comma-joined, no truncation).
  - `reminders` defaults **true** (FrameNotes doesn't change it).
- YASB's toast: WinRT `ToastNotificationManager.CreateToastNotifier(<YASB AUMID>)`, ToastGeneric XML with `<image placement="appLogoOverride" hint-crop="circle" src="<YASB icon>"/>`, two `<text>` elements (title, message). Native port: use `windows` crate `UI_Notifications` with the app's own AUMID (unpackaged apps need a Start-menu shortcut carrying `System.AppUserModel.ID` — and optionally `ToastActivatorCLSID` — for toasts to show).

### 5.4 Clipboard
Copy uses a hidden TextEdit's `copy()`: plain Unicode text. Native: `OpenClipboard` + `SetClipboardData(CF_UNICODETEXT)`.

## 6. Config read
Widget properties only (all defaults above); none overridden in config.yaml. No hotkey.

## 7. Edge cases / gotchas
1. **Focus model is the hardest part**: the drawer is a non-activating tool window when hover-opened (typing goes to the foreground app); the first press on any text field must make the window focusable, activate it (`SetForegroundWindow` restrictions — YASB/Qt calls `requestActivate`; from a click in your own window this is allowed) and focus the control in the same click. Losing activation closes a pinned drawer.
2. Need real multi-line (notes) and single-line (tasks, new-item field) text editing with caret, selection, IME, clipboard shortcuts (Ctrl+C/V/X/A/Z), wrapping and auto-growing height — rendered with DirectWrite. Consider hosting native EDIT/RichEdit controls in the layered window only if they can be styled; otherwise implement a small text editor.
3. Note edits save on every keystroke (debounced) and bump `updated`; the timestamp line updates live. Emptying a note and blurring deletes it.
4. Escape in a task field reverts and is consumed; Escape in a note TextArea is not handled by it and (presumably) propagates to the holder => closes the drawer (ambiguous: Qt TextArea doesn't accept Escape by default, so it propagates).
5. `editingFinished` on a TextField fires on Enter and on focus loss; empty => task removed.
6. String date comparison relies on zero-padded `yyyy-MM-dd` local dates. Day rollover is detected at most 60 s late.
7. "Next week" uses `Date.now() + 7*86400000` (DST-naive), then local date key.
8. Tab counts: Notes = all notes; Tasks = open tasks only.
9. The window resizes as the content height changes; the panel length is fixed (392) but depth follows the content, capped by list max 420 + other rows.
10. IconButtons whose colour is overridden (pin, check, flag, calendar) do not get the accent hover colour; plain ones (copy, delete, arrows) do.
11. A read failure (corrupt JSON) leaves the lists empty and silently blocks all saves for that session (YASB logs a warning; no UI error shown in FrameNotes).
12. MonthGrid weekday start follows the Windows locale (Qt.locale()).
13. The hover stretch opens the drawer even when another top-bar drawer (dashboard) is open; `lastOpened` decides which panel `barHolds` applies to.

### Material Symbols glyphs used (ligature names; DirectWrite applies the font's ligatures when drawing the name. Codepoints — verify against the installed font):
| name | codepoint |
|---|---|
| sticky_note_2 | U+F1FC |
| checklist | U+E6B1 |
| content_copy | U+E14D |
| push_pin | U+F10D |
| delete | U+E872 |
| check_circle | U+E86C |
| radio_button_unchecked | U+E836 |
| event | U+E878 |
| flag | U+E153 |
| calendar_month | U+EBCC |
| arrow_back | U+E5C4 |
| chevron_left | U+E5CB |
| chevron_right | U+E5CC |
