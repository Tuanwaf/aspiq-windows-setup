# FrameDashboard, tab 2 "Performance" (PerformancePage.qml + HistoryGraph.qml)

Sources: `widgets\FrameDashboard\PerformancePage.qml` (447 lines), `HistoryGraph.qml` (105 lines, from the amnweb.hwmonitor
addon). Tokens and helpers are defined in `FrameDashboard.md`. Card = `card` colour, radius 18. Label = Rubik 12 `text`.
Icon = Material Symbols **18 px** `accent` by default.

## 1. Layout
GridLayout, **3 columns**, row/column spacing **10**:
```
row 0: [CPU Chip  (300)] [GPU Chip (300)] [Memory Ring (200, rowSpan 2)]
row 1: [Storage Ring    ] [Network card  ]          (Memory continues)
```
The column widths are max(300, 200) = 300, 300, 200, so the page is ≈ **820** wide. Height ≈ chip (~160) + 10 + max(ring ~206, network ~170)
≈ **375**. All cells fill their cell.
Reference (old): `.github\screenshots\performance.png`.

## 2. Chip (CPU and GPU cards)
- implicit 300 × (column + 32). The column fills with **16** margins, spacing **12**.
- Header row (spacing 10):
  - IconTile: **34×34**, radius **11**, `accent` α**0.14**, glyph **19 px** `accent` centred. Aligned to the top.
  - Title column (fillWidth, top, spacing 0): title **15 px weight 700**; subtitle (if non-empty) **11 px** `textTertiary`, elide.
  - Usage badge (top): height **54**, width `max(72, valueWidth + 24)`, radius **18**, `accent` α0.14. Centred column with
    spacing **-2**: `"Usage"` **9 px weight 600 letterSpacing 1** `textTertiary`; `round(value)%` **22 px weight 700**.
- Info row (spacing 8):
  - Icon **15 px** `textTertiary`: `device_thermostat` if temp > 0, else `info`.
  - Text 12 px `textSecondary`: `"NN °C"` if temp > 0, else `details`.
  - If temp > 0: a bar (fillWidth) of height **4**, radius 2, track `hover`, fill = `w * min(1, temp/100)`, colour `critical`
    if temp ≥ **85** else `accent`. Else an empty filler.
- A filler that takes the remaining height.
- HistoryGraph: fillWidth, height **34**, visible if history has > 1 sample, line `accent`, no grid, max 100.

### CPU chip
- glyph `memory`, title "CPU", subtitle = `(sensors.cpu.name || cpuName).trim()`. `cpuName` comes from
  `(Get-CimInstance Win32_Processor | Select -First 1).Name`, read once on the first open.
- value = `cpu.percent.total`; temp = `sensors.cpu.temp` (0 without the sensors task, so it shows the details text).
- details = `"%.2f GHz · P cores / T threads"` where GHz = `(sensors.cpu.clock || cpu.freq.current || 0)/1000` (MHz → GHz,
  2 decimals), P = `cpu.cores.physical`, T = `cpu.cores.total`. Example: `"4.21 GHz · 8 cores / 16 threads"`.
- history = `cpuHistory` (60 × 1 s).

### GPU chip
- glyph `developer_board`, title "GPU", subtitle = `gpu.name || sensors.gpu.name || ""`.
- value = `gpu.utilization`; temp = `sensors.gpu.temp || gpu.temp || 0` (YASB has NVML/ADL temps, so this usually shows a temperature).
- details = `"%s / %s GB video memory"` with `gigabytes(mem_used)`, `gigabytes(mem_total)` (1 decimal, GiB).
  It only shows when temp is 0.
- history = `gpuHistory`.

## 3. Ring (Memory and Storage)
- implicitWidth 200, implicitHeight = column + 32. The column fills with **16** margins, spacing **10**:
  - Title row (spacing 8): Icon 18 px `accent`; title **15 px weight 700**.
  - Dial holder (fill, implicit 120×120). Dial size = `min(holderW, holderH, 140)`, centred:
    - Track arc: centre (size/2, size/2), radius `size/2 - 6`, **start 135°, sweep 270°** (Qt angles: 0° = 3 o'clock, positive is
      clockwise on screen, so it starts at the bottom-left and goes over the top to the bottom-right). Stroke **9**, round caps, `hover`.
    - Value arc: same start, sweep `270 * max(0.003, min(100, v)/100)`, stroke 9, round caps, `accent`; the sweep animates
      **400 ms fadeIn**.
    - Centre column (spacing -2): `round(v)%` **26 px weight 700**; `"Used"` **11 px** `textTertiary`.
  - Amounts: centred, **12 px weight 600** `textSecondary`.
- Memory: glyph `memory_alt`, title "Memory", v = `memory.virtual.percent`, amounts `"%s / %s GB"` with `gigabytes(used)` and
  `gigabytes(total)` (1 decimal). Because it spans 2 rows the dial can grow up to the 140 cap.
- Storage: glyph `hard_drive`, title "Storage". Data comes from a Process **every 60 000 ms while this page is visible** (the page is visible only when it
  is the current tab and the panel is shown; it also runs once when it becomes active):
  `powershell -NoProfile -NonInteractive -Command "$d = Get-PSDrive ($env:SystemDrive.TrimEnd(':')); @{ used = [double]$d.Used; free = [double]$d.Free } | ConvertTo-Json -Compress"`.
  v = `100*used/(used+free)`; amounts `"%d / %d GB"` with `round(bytes/1073741824)` (integers), or `"Reading…"` before the first reading.
  Native: `GetDiskFreeSpaceExW("C:\\")`, every 60 s while visible (cheap enough to do on each open too).

## 4. Network card
- implicitHeight = column + 32. The column fills with **16** margins, spacing **8**:
  - Title row (spacing 8): `swap_vert` 18 px `accent`; "Network" **15 px weight 700**.
  - HistoryGraph (fillWidth, **fillHeight**, minHeight **40**), visible if > 1 sample: values = `downloadHistory`,
    maximum = `max(1024, ...downloadHistory, ...uploadHistory)`, `accent`, no grid. The upload history only influences the scale; it is never drawn.
  - 3 rows (each fillWidth, spacing 8): icon **15 px** `textTertiary`, name (fillWidth) 12 px `textSecondary`, value **12 px weight 700** `text`:
    - `download` "Download" `speed(downloadRate)`
    - `upload` "Upload" `speed(uploadRate)`
    - `sync_alt` "This session" `"↓ <speed(sessionDownloaded) without /s>   ↑ <…uploaded>"` (three spaces between; units
      B/KB/MB/GB base 1024).

## 5. HistoryGraph (port exactly)
Inputs: `values` (oldest first), `maximum` (default 100), `lineColor`, `lineWidth 2`, `fill true`, `grid` (false here).
- Points: `x = n>1 ? i * W/(n-1) : W`; `y = 1 + (H-2) * (1 - clamp(v/maximum, 0, 1))` (0 if maximum ≤ 0).
- Line: a Catmull-Rom-like cubic through the points with tension 0.2 and **y-clamped control points** (no overshoot):
  ```
  for i in 0..n-2: p0=P[max(0,i-1)], p1=P[i], p2=P[i+1], p3=P[min(n-1,i+2)]
    lo=min(p1.y,p2.y), hi=max(p1.y,p2.y)
    c1 = (p1.x + (p2.x-p0.x)*0.2, clamp(p1.y + (p2.y-p0.y)*0.2, lo, hi))
    c2 = (p2.x - (p3.x-p1.x)*0.2, clamp(p2.y - (p3.y-p1.y)*0.2, lo, hi))
    C c1 c2 p2
  ```
- Fill: the path `M 0 H, L <line points…>, L W H, Z`, filled with a vertical linear gradient from y=0 to y=H: `lineColor` α**100/255**
  at the top → α**10/255** at the bottom.
- Stroke: the line, width 2, **flat caps, bevel joins**.
- Grid (unused here): 1 px lines every 16 px from the right/bottom edges plus the top/left edges, colour `gridColor`.
- The 60-sample window is not time-shifted smoothly. It jumps by one sample each second (no scrolling animation).

## 6. Data (see FrameDashboard.md §8 for the native APIs)
| field | YASB | refresh |
|---|---|---|
| cpu.percent.total, freq.current (MHz), cores.physical/total | CpuMonitor (PDH) | monitor default; history 1 s |
| gpu.utilization, name, temp, mem_used, mem_total | GpuMonitor (PDH + DXGI + NVML/ADL) | same |
| memory.virtual.percent/used/total | MemoryMonitor (GlobalMemoryStatusEx) | same |
| network.downloadRate/uploadRate/sessionDownloaded/sessionUploaded | NetworkTrafficMonitor (adapter "auto") | same |
| system drive used/free | PowerShell Get-PSDrive | 60 s while the tab is visible |
| sensors cpu/gpu name/temp/clock | `%ProgramFiles%\yasbelestia\sensors.json` (optional) | 2 s while open |
The monitors are created only while the panel is open, so the first second after opening shows zeros.

## 7. Gotchas
- `gpuClock` (nvidia-smi every 2 s on this tab) is collected but **never displayed**. Don't port it.
- Qt `PathAngleArc` angles: 0° = +x (3 o'clock), positive = clockwise (y down). The ring's 135° start = 7:30 position.
  D2D `ArcSegment`: compute the end points with the same convention.
- If the GPU has a temperature (NVIDIA/AMD via vendor libs), the VRAM detail line is hidden. Its "info" row then shows the temp bar instead.
- The percentages shown in the chip badge are `Math.round`, which rounds half up.
