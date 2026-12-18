pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Shapes
import Yasb.Common
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../../layouts"
import "../FrameWelcome"

// A dashboard that grows down out of a top bar, like Caelestia's: weather, you, the time, a calendar, CPU, memory and
// GPU, and what's playing. Resting the pointer on the middle of the bar opens it until the pointer leaves; the hotkey
// opens it until the hotkey, Escape or a click elsewhere. It takes no room on the bar.
Item {
    id: dashboard

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // Length of the stretch in the middle of the bar that opens the dashboard, in pixels
    property int hoverLength: 400
    // How long the dashboard stays after the pointer leaves it, in milliseconds: just enough to cross into the panel
    property int closeDelay: 80
    // How far past the panel's edge the pointer still counts as on it, in pixels
    property real hoverMargin: 16
    property string locationId: "weather"
    // metric or imperial
    property string units: ThemeSettings.units
    // The window manager running, found each time the dashboard opens
    property string windowManager: ""
    // The curves where the panel meets the bar, its bottom corners and the space around its contents
    property real fillet: 18
    property real cornerRadius: 24
    property real padding: 16
    property real spacing: 10
    property real cardRadius: 18
    property int spatialDuration: 450
    property list<real> spatialCurve: [0.38, 1.21, 0.22, 1, 1, 1]
    property int fadeDuration: 220
    property color panelColor: bar.color
    property color cardColor: theme.colors.card
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property color accentColor: theme.colors.accent
    property color textOnAccentColor: theme.colors.textOnAccent
    property color trackColor: theme.colors.hover
    property font font
    font.family: theme.popup.font.family
    font.pixelSize: 12
    property font iconFont
    iconFont.family: theme.popup.iconFont.family

    property bool pinned: false
    // Widths of the Dashboard tab's outer and middle columns
    property int sideColumn: 200
    property int middleColumn: 300
    property date now: new Date()
    // Follows Windows' short time format: an H in it means 24-hour time
    property bool use24Hour: ThemeSettings.use24Hour
    // The tab shown; it stays when the dashboard closes
    property int currentTab: 0
    // Whether the small player under the top bar's middle shows while the dashboard is closed, kept across restarts
    readonly property bool mediaPinned: ThemeSettings.mediaPinned
    // The small player and the notification cards show on the main screen only
    readonly property bool primary: Qt.application.screens.length > 0 && Qt.application.screens[0].name === bar.screenName
    readonly property bool miniShown: mediaPinned && primary && player.available && !panel.visible
        && (bar.Window.window?.visible ?? true)
    // The player's app icon, from its window: "" when it has none open
    readonly property string sourceIcon: (windowList.item?.windows ?? [])
        .find(w => w.process.toLowerCase() === player.process.toLowerCase())?.icon ?? ""

    function togglePin() {
        ThemeSettings.set("mediaPinned", !mediaPinned)
    }

    onMiniShownChanged: miniShown ? mini.open(false) : mini.close()

    // Already pinned at startup: opened once the bar has its place on the screen
    Timer {
        interval: 1500
        running: true
        onTriggered: {
            if (dashboard.miniShown)
                mini.open(false)
        }
    }

    Loader {
        id: windowList

        active: panel.visible || dashboard.miniShown
        sourceComponent: WindowList {}
    }
    // What the pages read beside the dashboard's own properties
    readonly property var services: ({ forecast, power, player, claudeUsage, monitors, panel })

    readonly property var tabs: [
        { name: qsTr("Dashboard"), glyph: "dashboard" },
        { name: qsTr("Media"), glyph: "music_note" },
        { name: qsTr("Performance"), glyph: "speed" },
        { name: qsTr("Weather"), glyph: "partly_cloudy_day" }
    ]

    function gigabytes(bytes: real): string {
        return (bytes / 1073741824).toFixed(1)
    }

    readonly property var pictures: ({
        sunnyDay: "sunny-day.svg", clearNight: "clear-night.svg", cloudyDay: "cloudy-day.svg",
        cloudyNight: "cloudy-night.svg", foggyDay: "foggy.svg", foggyNight: "foggy.svg",
        drizzleDay: "drizzle.svg", drizzleNight: "drizzle.svg", rainyDay: "rainy-day.svg",
        rainyNight: "rainy-night.svg", snowyDay: "snowy.svg", snowyNight: "snowy.svg",
        thunderstormDay: "thunderstorm.svg", thunderstormNight: "thunderstorm.svg"
    })

    // The pictures belong to FrameWeather, so the two widgets show the same ones
    function picture(condition: string): url {
        return Qt.resolvedUrl("../FrameWeather/icons/" + (pictures[condition] ?? "sunny-day.svg"))
    }

    function uptimeText(seconds: int): string {
        const days = Math.floor(seconds / 86400)
        const hours = Math.floor(seconds % 86400 / 3600)
        const minutes = Math.floor(seconds % 3600 / 60)
        return days > 0 ? qsTr("%1 d %2 h").arg(days).arg(hours)
            : hours > 0 ? qsTr("%1 h %2 min").arg(hours).arg(minutes) : qsTr("%1 min").arg(minutes)
    }

    function timeText(seconds: real): string {
        const s = Math.max(0, Math.floor(seconds))
        return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`
    }

    // Off until it's set in the welcome guide's settings
    Hotkey {
        keys: ThemeSettings.dashboardHotkey
        onActivated: dashboard.toggle()
    }

    function toggle() {
        if (panel.visible && !exit.running)
            close()
        else
            open(true)
    }

    function open(pin: bool) {
        closeTimer.stop()
        bar.lastOpened = dashboard
        if (panel.visible && !exit.running) {
            // A hover doesn't undo the hotkey, the hotkey keeps a hovered dashboard open
            if (pin && !pinned) {
                pinned = true
                panel.requestActivate()
                keys.forceActiveFocus()
            }
            return
        }
        pinned = pin
        exit.stop()
        panel.framesUntilHidden = 0
        now = new Date()
        power.refresh()
        windowManagerCheck.run()
        sensorsInstalled = FileStore.exists(sensorsFile)
        if (cpuName === "")
            cpuNameCheck.run()
        claudeUsage.run()
        fetchLyrics()
        panel.place()
        panel.show()
        panel.raise()
        if (pin) {
            panel.requestActivate()
            keys.forceActiveFocus()
        }
        enter.restart()
    }

    function close() {
        if (!panel.visible || exit.running)
            return
        enter.stop()
        exit.restart()
    }

    // Whether the pointer is on the panel: over its full size from the start, so a quick move down from the bar
    // lands on it while it's still growing, and up to hoverMargin past its edge, so a hand resting on the edge can't
    // make it flicker. Once it starts closing it finishes: the pointer coming back onto it doesn't grow it again
    property bool pointerOnPanel: false
    // The pointer on the bar beside the open panel, up to hoverMargin past its ends: it stays open there, not only on
    // the hover stretch that opened it, since nothing shows where that stretch ends (see frame.qml's pointerAlong)
    readonly property bool barHolds: {
        const along = bar.pointerAlong
        if (!panel.visible || exit.running || bar.lastOpened !== dashboard || along === undefined || isNaN(along))
            return false
        const local = along - panel.x
        return local >= panel.start - hoverMargin && local <= panel.start + panel.length + hoverMargin
    }
    onBarHoldsChanged: if (!barHolds && !zoneHover.hovered && !pointerOnPanel) closeTimer.restart()

    function trackPointer(inWindow: bool, position: point) {
        const on = inWindow && !exit.running && panel.onPanel(position.x, position.y, hoverMargin)
        if (on === pointerOnPanel)
            return
        pointerOnPanel = on
        if (!on)
            closeTimer.restart()
    }

    // The bar hides widgets with no size, so the dashboard takes the hover stretch; nothing is drawn there
    implicitWidth: hoverLength
    implicitHeight: bar.height

    Timer {
        id: closeTimer

        interval: dashboard.closeDelay
        onTriggered: {
            if (!dashboard.pinned && !zoneHover.hovered && !dashboard.pointerOnPanel && !dashboard.barHolds)
                dashboard.close()
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: panel.visible
        onTriggered: dashboard.now = new Date()
    }

    // The stretch of the bar that opens the dashboard
    HoverHandler {
        id: zoneHover

        onHoveredChanged: hovered ? dashboard.open(false) : closeTimer.restart()
    }

    WeatherForecast {
        id: forecast

        hideDecimal: true
        locationId: dashboard.locationId
        units: dashboard.units
        // Matches FrameWeather, so both share one fetch
        forecastDays: 5
        timeFormat: dashboard.use24Hour ? "24h" : "12h"
    }

    PowerSession {
        id: power
    }

    NowPlaying {
        id: player

        // Each second while the position shows; rarely while nothing shows it
        positionInterval: panel.visible || dashboard.miniShown ? 1000 : 30000
        onThumbnailChanged: dashboard.coverTries = 0
    }

    // YASB can be asked for a cover before it has it, right after starting; the request fails and isn't made again,
    // so a failed cover is asked for again, a second later, a few times
    property bool coverBlank: false
    property int coverTries: 0

    function coverFailed(status: int) {
        if (status === Image.Error && coverTries < 5 && !coverRetry.running)
            coverRetry.start()
    }

    Timer {
        id: coverRetry

        interval: 1000
        onTriggered: {
            dashboard.coverTries++
            dashboard.coverBlank = true
            dashboard.coverBlank = false
        }
    }

    // Lyrics from lrclib.net for what's playing, sent the track's title and artist: each line with its time in
    // seconds, or -1 when the lyrics aren't synced
    property var lyrics: []
    property string lyricsKey: ""
    // loading, ready or none
    property string lyricsState: "none"
    // Where the track is, on a clock of its own: it runs from the last anchor while playing and only takes Windows'
    // position again when that differs by more than resyncThreshold seconds (a seek, a new track), because the
    // position Windows reports often lags a little and would make the lyrics step back
    property real playhead: 0
    property real anchorPosition: 0
    property real anchorTime: 0
    property real resyncThreshold: 1.5

    function estimate(): real {
        return player.playing ? anchorPosition + (Date.now() - anchorTime) / 1000 : anchorPosition
    }

    function anchor(position: real) {
        anchorPosition = position
        anchorTime = Date.now()
        playhead = position
    }
    // Seconds the lyrics wait behind the track; synced lyrics mark when a line starts, so a little delay keeps the
    // fill on the voice instead of ahead of it
    property real lyricsDelay: 0.35
    readonly property real lyricTime: playhead - lyricsDelay
    readonly property int lyricIndex: {
        let found = -1
        for (let i = 0; i < lyrics.length; i++) {
            if (lyrics[i].time < 0 || lyrics[i].time > lyricTime)
                break
            found = i
        }
        return found
    }

    // Synced lyrics: [mm:ss.xx] starts a line; enhanced ones also carry <mm:ss.xx> before words, kept as marks
    // with the character they start at, so those lines fill word by word on time
    function parseLrc(text: string): var {
        const lines = []
        const lineTag = /\[(\d+):(\d+(?:\.\d+)?)\]/g
        const wordTag = /<(\d+):(\d+(?:\.\d+)?)>/g
        for (const raw of text.split("\n")) {
            const body = raw.replace(/\[[^\]]*\]/g, "")
            const marks = []
            let words = ""
            let last = 0
            let match
            wordTag.lastIndex = 0
            while ((match = wordTag.exec(body)) !== null) {
                words += body.slice(last, match.index)
                marks.push({ time: Number(match[1]) * 60 + Number(match[2]), offset: words.length })
                last = match.index + match[0].length
            }
            words += body.slice(last)
            // QML's JavaScript has no trimStart or trimEnd
            const trimmed = words.replace(/^\s+/, "")
            const shift = words.length - trimmed.length
            words = trimmed.replace(/\s+$/, "")
            for (const mark of marks)
                mark.offset = Math.max(0, Math.min(words.length, mark.offset - shift))
            lineTag.lastIndex = 0
            while ((match = lineTag.exec(raw)) !== null)
                lines.push({ time: Number(match[1]) * 60 + Number(match[2]), text: words, marks: marks })
        }
        return lines.sort((a, b) => a.time - b.time)
    }

    // How many characters of a line are sung at a time, fractional for the letter being sung. Word marks give it
    // exactly; otherwise the line fills at a singing pace (charSeconds a letter) within its time
    property real charSeconds: 0.11

    function sungChars(index: int, at: real): real {
        const line = lyrics[index]
        if (!line || line.time < 0)
            return 0
        const length = line.text.length
        const marks = line.marks ?? []
        if (marks.length > 0) {
            let chars = 0
            for (let i = 0; i < marks.length; i++) {
                const mark = marks[i], next = marks[i + 1]
                if (at < mark.time)
                    break
                const end = next ? next.offset : length
                const span = next ? Math.max(0.05, next.time - mark.time) : Math.max(0.3, (end - mark.offset) * charSeconds)
                chars = mark.offset + (end - mark.offset) * Math.min(1, (at - mark.time) / span)
            }
            return chars
        }
        const next = lyrics[index + 1]
        const gap = next && next.time >= 0 ? next.time - line.time : 4
        const span = Math.max(0.6, Math.min(gap * 0.9, length * charSeconds))
        return length * Math.max(0, Math.min(1, (at - line.time) / span))
    }

    function escapeHtml(text: string): string {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    }

    // A line as rich text: the sung part in the accent, the letter being sung fading into it, the rest dim
    function karaoke(text: string, chars: real, lit: color, dim: color): string {
        const whole = Math.floor(chars)
        const edge = text.charAt(whole)
        const tint = Qt.tint(dim, Qt.alpha(lit, chars - whole))
        return `<span style="color:${lit}">${escapeHtml(text.slice(0, whole))}</span>`
            + (edge ? `<span style="color:${tint}">${escapeHtml(edge)}</span>` : "")
            + `<span style="color:${dim}">${escapeHtml(text.slice(whole + 1))}</span>`
    }

    function fetchLyrics() {
        const key = player.available && player.title ? `${player.artist}|${player.title}` : ""
        if (key === lyricsKey)
            return
        lyricsKey = key
        lyrics = []
        if (key === "") {
            lyricsState = "none"
            return
        }
        lyricsState = "loading"
        const request = new XMLHttpRequest()
        request.onreadystatechange = () => {
            if (request.readyState !== XMLHttpRequest.DONE || key !== lyricsKey)
                return
            let results = []
            try {
                results = request.status === 200 ? JSON.parse(request.responseText) : []
            } catch (error) {
                results = []
            }
            // Synced lyrics first, then the one closest in length to the track
            const length = player.duration
            results.sort((a, b) => (!!b.syncedLyrics - !!a.syncedLyrics)
                || (length > 0 ? Math.abs(a.duration - length) - Math.abs(b.duration - length) : 0))
            const best = results.find(result => result.syncedLyrics || result.plainLyrics)
            if (best?.syncedLyrics)
                lyrics = parseLrc(best.syncedLyrics)
            else if (best?.plainLyrics)
                lyrics = best.plainLyrics.split("\n").map(line => ({ time: -1, text: line.trim(), marks: [] }))
            lyricsState = lyrics.length > 0 ? "ready" : "none"
        }
        request.open("GET", `https://lrclib.net/api/search?track_name=${encodeURIComponent(player.title)}`
            + `&artist_name=${encodeURIComponent(player.artist)}`)
        request.send()
    }

    Connections {
        target: player

        function onTitleChanged() {
            dashboard.anchor(player.position)
            if (panel.visible)
                dashboard.fetchLyrics()
        }

        function onPlayingChanged() {
            dashboard.anchor(player.position)
        }

        function onPositionChanged() {
            if (!player.playing || Math.abs(player.position - dashboard.estimate()) > dashboard.resyncThreshold)
                dashboard.anchor(player.position)
        }
    }

    Timer {
        interval: 33
        repeat: true
        running: panel.visible && dashboard.currentTab === 1 && player.playing
        onTriggered: dashboard.playhead = dashboard.estimate()
    }

    // Claude's plan limits from Claude Code's sign-in, through the amnweb.claudeusage addon's script, claude-usage.ps1 (it asks
    // api.anthropic.com and caches the answer), read every 5 minutes while the dashboard shows
    readonly property string claudeScript: decodeURIComponent(Qt.resolvedUrl("claude-usage.ps1")
        .toString().replace(/^file:\/\/\/(?=[A-Za-z]:)/, "").replace(/^file:/, ""))
    readonly property var claudeLimits: (claudeUsage.data?.limits ?? []).map(limit => ({
        name: limit.key === "five_hour" ? qsTr("5 hours") : limit.key === "seven_day" ? qsTr("7 days") : limit.name,
        percent: limit.percent ?? 0,
        resetsAt: limit.resetsAt ?? 0
    }))

    function resetText(resetsAt: real): string {
        if (!resetsAt)
            return ""
        const minutes = Math.max(0, Math.floor((resetsAt - now.getTime()) / 60000))
        const days = Math.floor(minutes / 1440), hours = Math.floor(minutes / 60) % 24, rest = minutes % 60
        const left = days ? `${days}d ${hours}h` : hours ? `${hours}h ${rest}m` : `${rest}m`
        const at = new Date(resetsAt)
        const time = Qt.formatTime(at, use24Hour ? "HH:mm" : "h:mm AP")
        return qsTr("Resets in %1").arg(left) + "\n" + (days ? `${Qt.locale().dayName(at.getDay(), Locale.ShortFormat)} ${time}` : time)
    }

    Process {
        id: cpuNameCheck

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            "(Get-CimInstance Win32_Processor | Select-Object -First 1).Name"]
        onFinished: dashboard.cpuName = output.trim()
    }

    Process {
        id: windowManagerCheck

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            "(Get-Process komorebi, glazewm, leopardwm -ErrorAction SilentlyContinue | Select-Object -First 1).Name"]
        onFinished: dashboard.windowManager = ({ komorebi: "komorebi", glazewm: "GlazeWM", leopardwm: "LeopardWM" })[
            output.trim()] ?? qsTr("No tiling")
    }

    // Where the theme keeps the files it fetches: %LOCALAPPDATA%\YASB\data, in this widget's folder
    DataFolder {
        id: dataFolder
    }

    Process {
        id: claudeUsage

        command: [(Environment.value("SystemRoot") || "C:/Windows") + "/System32/WindowsPowerShell/v1.0/powershell.exe",
            "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File", dashboard.claudeScript,
            "usage", "300000", "cached", "-CacheHome", dataFolder.file("claude-usage")]
        format: "json"
        interval: 300000
        timeout: 25000
        active: panel.visible
    }

    Process {
        command: ["nvidia-smi.exe", "--query-gpu=clocks.gr", "--format=csv,noheader,nounits"]
        interval: 2000
        active: panel.visible && dashboard.currentTab === 2 && !dashboard.sensors.gpu && /nvidia/i.test(monitors.item?.gpu.data.name ?? "")
        onFinished: dashboard.gpuClock = parseInt(output) || 0
        onFailed: dashboard.gpuClock = 0
    }

    // Read only while the dashboard shows
    Loader {
        id: monitors

        active: panel.visible
        sourceComponent: QtObject {
            property CpuMonitor cpu: CpuMonitor {}
            property MemoryMonitor memory: MemoryMonitor {}
            property GpuMonitor gpu: GpuMonitor {}
            property NetworkTrafficMonitor network: NetworkTrafficMonitor {}
        }
    }

    // The last minute of each reading, a sample a second while the dashboard shows, oldest first
    property list<real> cpuHistory: []
    property list<real> gpuHistory: []
    property list<real> memoryHistory: []
    property list<real> downloadHistory: []
    property list<real> uploadHistory: []
    property int historyLength: 60
    // What sensors.ps1 reads as administrator, when it's installed: cpu and gpu, each with temp, clock, voltage and
    // power; empty while there is no fresh reading
    property var sensors: ({})
    readonly property string sensorsFile: "%ProgramFiles%/yasbelestia/sensors.json"
    property bool sensorsInstalled: FileStore.exists(sensorsFile)
    // The lowest and highest temperature of cpu and gpu seen while the dashboard showed, since YASB started
    property var extremes: ({})
    // The processor's name, for when sensors.ps1 isn't installed; read once
    property string cpuName: ""

    function range(part: string): string {
        const known = extremes[part]
        return known ? qsTr("%1 – %2 °C").arg(Math.round(known.min)).arg(Math.round(known.max)) : ""
    }
    // The NVIDIA card's core clock in MHz, from nvidia-smi while the performance page shows without sensors.ps1
    property int gpuClock: 0

    // The parts of a detail line that have a value, joined
    function join(parts: list<string>): string {
        return parts.filter(part => part !== "").join(" · ")
    }

    function sample(list: list<real>, value: real): list<real> {
        const next = Array.from(list)
        next.push(value)
        return next.slice(-historyLength)
    }

    function speed(bytesPerSecond: real): string {
        const units = ["B/s", "KB/s", "MB/s", "GB/s"]
        let value = Math.max(0, bytesPerSecond)
        let unit = 0
        while (value >= 1024 && unit < units.length - 1) {
            value /= 1024
            ++unit
        }
        return `${value.toFixed(value < 10 && unit > 0 ? 1 : 0)} ${units[unit]}`
    }

    Timer {
        interval: 1000
        repeat: true
        running: monitors.item !== null
        onTriggered: {
            const readings = monitors.item
            dashboard.cpuHistory = dashboard.sample(dashboard.cpuHistory, readings.cpu.data?.percent?.total ?? 0)
            dashboard.gpuHistory = dashboard.sample(dashboard.gpuHistory, readings.gpu.data?.utilization ?? 0)
            dashboard.memoryHistory = dashboard.sample(dashboard.memoryHistory, readings.memory.data?.virtual?.percent ?? 0)
            dashboard.downloadHistory = dashboard.sample(dashboard.downloadHistory, readings.network.data?.downloadRate ?? 0)
            dashboard.uploadHistory = dashboard.sample(dashboard.uploadHistory, readings.network.data?.uploadRate ?? 0)
        }
    }

    // sensors.ps1's readings, only while the dashboard shows
    Timer {
        interval: 2000
        repeat: true
        running: dashboard.sensorsInstalled && panel.visible
        triggeredOnStart: true
        onTriggered: {
            let reading = {}
            try {
                reading = JSON.parse(FileStore.read(dashboard.sensorsFile) || "{}")
            } catch (e) {
                // Read while it was being written; the next one has it whole
            }
            dashboard.sensors = Date.now() / 1000 - (reading.time ?? 0) < 10 ? reading : {}
            const extremes = Object.assign({}, dashboard.extremes)
            for (const part of ["cpu", "gpu"]) {
                const temp = dashboard.sensors[part]?.temp
                if (!temp)
                    continue
                const known = extremes[part] ?? { min: temp, max: temp }
                extremes[part] = { min: Math.min(known.min, temp), max: Math.max(known.max, temp) }
            }
            dashboard.extremes = extremes
        }
    }

    component Label: Text {
        color: dashboard.textColor
        font.family: dashboard.font.family
        font.pixelSize: dashboard.font.pixelSize
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    PopupWindow {
        id: panel

        property real reveal: 0
        property real contentsShown: 0
        property int framesUntilHidden: 0
        // The panel takes the current tab's size, morphing to the next one's when the tab changes
        property real targetDepth: contents.implicitHeight + 2 * dashboard.padding
        property real length: contents.implicitWidth + 2 * dashboard.padding
        readonly property real shownDepth: Math.max(0, targetDepth * reveal)
        readonly property real start: (width - length) / 2

        Behavior on targetDepth {
            enabled: panel.visible
            NumberAnimation { duration: dashboard.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: dashboard.spatialCurve }
        }
        Behavior on length {
            enabled: panel.visible
            NumberAnimation { duration: dashboard.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: dashboard.spatialCurve }
        }

        // Centered on the bar, hanging from it, big enough for the biggest tab and the panel's overshoot, so the
        // window never resizes while the panel morphs
        function place() {
            const origin = dashboard.bar.mapToGlobal(0, 0)
            let pageWidth = 0, pageHeight = 0
            for (const page of pages.children) {
                pageWidth = Math.max(pageWidth, page.implicitWidth)
                pageHeight = Math.max(pageHeight, page.implicitHeight)
            }
            const chrome = contents.implicitHeight - pages.Layout.preferredHeight
            width = Math.max(tabBar.implicitWidth, pageWidth) + 2 * dashboard.padding + 2 * dashboard.fillet
            height = Math.ceil((chrome + pageHeight + 2 * dashboard.padding) * 1.15)
            x = Math.round(origin.x + (dashboard.bar.width - width) / 2)
            y = Math.round(origin.y + dashboard.bar.height)
        }

        function point(along: real, across: real): string {
            return `${along} ${across}`
        }

        // Whether a point of the window is on the panel at its full size, or within margin of it
        function onPanel(x: real, y: real, margin: real): bool {
            return x >= start - margin && x <= start + length + margin && y <= targetDepth + margin
        }

        function arc(radius: real, sweep: int, along: real, across: real): string {
            return `A ${radius} ${radius} 0 0 ${1 - sweep} ${point(along, across)}`
        }

        // The panel with a curve into the bar at each end; a shallow panel is a rounded mound hanging from the bar
        function outline(): string {
            const d = shownDepth, s = start, l = length
            if (d <= 0 || l <= 0)
                return ""
            const f = dashboard.fillet
            const c = Math.min(dashboard.cornerRadius, l / 2)
            const reach = f + c
            const run = d >= reach ? reach : Math.sqrt(reach * reach - (reach - d) * (reach - d))
            const meetAlong = run * f / reach
            const meetAcross = f + (d - c - f) * f / reach
            const first = s + c, last = s + l - c
            const path = [`M ${point(first - run, 0)}`]
            if (d >= reach)
                path.push(arc(f, 0, s, f), `L ${point(s, d - c)}`)
            else
                path.push(arc(f, 0, first - run + meetAlong, meetAcross))
            path.push(arc(c, 1, first, d), `L ${point(last, d)}`)
            if (d >= reach)
                path.push(arc(c, 1, s + l, d - c), `L ${point(s + l, f)}`)
            else
                path.push(arc(c, 1, last + run - meetAlong, meetAcross))
            path.push(arc(f, 0, last + run, 0), "Z")
            return path.join(" ")
        }

        // A tab that grows while shown, such as the weather when its forecast arrives, takes the window with it
        Connections {
            target: contents

            function onImplicitWidthChanged() {
                if (panel.visible)
                    panel.place()
            }

            function onImplicitHeightChanged() {
                if (panel.visible)
                    panel.place()
            }
        }

        onActiveChanged: {
            if (!active && visible && dashboard.pinned)
                dashboard.close()
        }
        onAfterAnimating: {
            if (framesUntilHidden === 0)
                return
            if (--framesUntilHidden === 0) {
                hide()
                reveal = 0
                contentsShown = 0
            } else {
                update()
            }
        }

        transientParent: null
        // Opened by hovering, it leaves the focus with the app in front
        flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.NoDropShadowWindowHint
            | (dashboard.pinned ? 0 : Qt.WindowDoesNotAcceptFocus)
        color: "transparent"
        title: "Frame Dashboard"

        ParallelAnimation {
            id: enter

            NumberAnimation {
                target: panel
                property: "reveal"
                to: 1
                duration: dashboard.spatialDuration
                easing.type: Easing.BezierSpline
                easing.bezierCurve: dashboard.spatialCurve
            }
            NumberAnimation {
                target: panel
                property: "contentsShown"
                to: 1
                duration: dashboard.fadeDuration
                easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
            }
        }

        ParallelAnimation {
            id: exit

            NumberAnimation {
                target: panel
                property: "reveal"
                to: 0
                duration: dashboard.spatialDuration * 0.55
                easing.type: Easing.BezierSpline; easing.bezierCurve: [0.05, 0.7, 0.1, 1, 1, 1]
            }
            NumberAnimation {
                target: panel
                property: "contentsShown"
                to: 0
                duration: dashboard.fadeDuration * 0.6
                easing.type: Easing.BezierSpline; easing.bezierCurve: [0.05, 0.7, 0.1, 1, 1, 1]
            }
            onFinished: {
                panel.framesUntilHidden = 2
                panel.update()
            }
        }

        // A press beside the panel closes it
        MouseArea {
            anchors.fill: parent
            onPressed: mouse => {
                if (!body.contains(mapToItem(body, mouse.x, mouse.y)))
                    dashboard.close()
            }
        }

        Item {
            id: keys

            Keys.onEscapePressed: dashboard.close()
        }

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            // A soft shadow under the panel, like Caelestia's elevation
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: "#000000"
                shadowOpacity: 0.5
                shadowBlur: 0.8
                blurMax: 24
            }

            ShapePath {
                fillColor: dashboard.panelColor
                strokeWidth: -1

                PathSvg {
                    path: panel.outline()
                }
            }
        }

        // Where the pointer counts as on the panel. This item holds the body and all its contents, so it keeps the
        // hover whatever is under the pointer, and the panel's shape is checked here instead of by its size
        Item {
            anchors.fill: parent

            HoverHandler {
                id: panelHover

                // Off once closed, so it never stays hovered while the dashboard is hidden
                enabled: panel.visible && panel.framesUntilHidden === 0
                onHoveredChanged: dashboard.trackPointer(hovered, point.position)
                onPointChanged: dashboard.trackPointer(hovered, point.position)
            }

            // The panel's body; the contents sit at its bottom, so they come down out of the bar with it
            Item {
                id: body

                x: panel.start
                width: panel.length
                height: panel.shownDepth
                clip: true

                ColumnLayout {
                    id: contents

                    x: dashboard.padding
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: dashboard.padding
                    opacity: panel.contentsShown
                    spacing: 12

                    RowLayout {
                        id: tabBar

                        Layout.fillWidth: true
                        spacing: 0

                        Repeater {
                            model: dashboard.tabs

                            delegate: Item {
                                id: tab

                                required property var modelData
                                required property int index
                                readonly property bool current: index === dashboard.currentTab
                                readonly property color tint: current ? dashboard.accentColor
                                    : tabHover.hovered ? dashboard.textColor : dashboard.secondaryColor

                                Layout.fillWidth: true
                                implicitHeight: tabColumn.implicitHeight + 10

                                ColumnLayout {
                                    id: tabColumn

                                    anchors.centerIn: parent
                                    spacing: 2

                                    Text {
                                        Layout.alignment: Qt.AlignHCenter
                                        text: tab.modelData.glyph
                                        color: tab.tint
                                        font.family: dashboard.iconFont.family
                                        font.pixelSize: 18
                                    }

                                    Label {
                                        Layout.alignment: Qt.AlignHCenter
                                        text: tab.modelData.name
                                        color: tab.tint
                                        font.weight: tab.current ? 600 : 400
                                    }
                                }

                                HoverHandler {
                                    id: tabHover

                                    cursorShape: Qt.PointingHandCursor
                                }

                                TapHandler {
                                    onTapped: dashboard.currentTab = tab.index
                                }
                            }
                        }
                    }

                    // The line under the tabs, with a stroke under the current one that slides to the next
                    Item {
                        Layout.fillWidth: true
                        Layout.topMargin: -12
                        implicitHeight: 3

                        readonly property real tabWidth: width / dashboard.tabs.length

                        Rectangle {
                            anchors.bottom: parent.bottom
                            width: parent.width
                            height: 1
                            color: dashboard.theme.colors.divider
                        }

                        Rectangle {
                            width: parent.tabWidth * 0.4
                            height: 3
                            radius: 1.5
                            x: dashboard.currentTab * parent.tabWidth + (parent.tabWidth - width) / 2
                            color: dashboard.accentColor

                            Behavior on x {
                                NumberAnimation {
                                    duration: dashboard.spatialDuration
                                    easing.type: Easing.BezierSpline
                                    easing.bezierCurve: dashboard.spatialCurve
                                }
                            }
                        }
                    }

                    // As big as the current tab, so the panel morphs to it; the new tab slides in from its side
                    StackLayout {
                        id: pages

                        // Each page takes the dashboard from here, as a page's own property of that name would shadow its id
                        readonly property Item host: dashboard
                        property int previous: dashboard.currentTab
                        readonly property Item page: children[currentIndex] ?? null

                        Layout.preferredWidth: page?.implicitWidth ?? 0
                        Layout.preferredHeight: page?.implicitHeight ?? 0
                        currentIndex: dashboard.currentTab
                        transform: Translate {
                            id: slide
                        }
                        onCurrentIndexChanged: {
                            slideIn.from = currentIndex > previous ? 40 : -40
                            previous = currentIndex
                            slideIn.restart()
                            fadeIn.restart()
                        }

                        NumberAnimation {
                            id: slideIn

                            target: slide
                            property: "x"
                            to: 0
                            duration: dashboard.spatialDuration
                            easing.type: Easing.BezierSpline
                            easing.bezierCurve: dashboard.spatialCurve
                        }

                        NumberAnimation {
                            id: fadeIn

                            target: pages
                            property: "opacity"
                            from: 0
                            to: 1
                            duration: dashboard.fadeDuration
                            easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
                        }

                        OverviewPage {
                            dashboard: pages.host
                        }
                        MediaPage {
                            dashboard: pages.host
                        }
                        PerformancePage {
                            dashboard: pages.host
                        }
                        WeatherPage {
                            dashboard: pages.host
                        }
                    }
                }
            }
        }
    }

    // The pinned player, small like a phone's island: the cover, the title and the music's bands,
    // grown out of the top bar's middle while the dashboard is closed. A click plays or pauses
    FrameDrawer {
        id: mini

        bar: dashboard.bar
        keepOpen: true
        padding: 6
        fillet: 12
        cornerRadius: 18
        title: "Frame Media"

        RowLayout {
            spacing: 10

            Item {
                implicitWidth: 24
                implicitHeight: 24

                Rectangle {
                    anchors.fill: parent
                    // Follows the island's corners: its radius less the padding
                    radius: mini.cornerRadius - mini.padding
                    color: dashboard.cardColor
                    visible: miniCover.status !== Image.Ready
                }

                Image {
                    id: miniCover

                    anchors.fill: parent
                    visible: false
                    source: dashboard.coverBlank ? "" : player.thumbnail
                    cache: false
                    onStatusChanged: dashboard.coverFailed(status)
                    sourceSize: Qt.size(48, 48)
                    fillMode: Image.PreserveAspectCrop
                }

                Rectangle {
                    id: miniCoverMask

                    anchors.fill: parent
                    radius: mini.cornerRadius - mini.padding
                    visible: false
                    layer.enabled: true
                }

                MultiEffect {
                    anchors.fill: parent
                    source: miniCover
                    visible: miniCover.status === Image.Ready
                    maskEnabled: true
                    maskSource: miniCoverMask
                }
            }

            // A fixed width, so the island keeps its size from track to track
            Label {
                Layout.preferredWidth: 260
                horizontalAlignment: Text.AlignHCenter
                text: {
                    const escape = text => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                    return player.artist === "" ? escape(player.title)
                        : `${escape(player.title)}<font color="${dashboard.secondaryColor}"> · ${escape(player.artist)}</font>`
                }
                textFormat: Text.StyledText
                elide: Text.ElideRight
                font.pixelSize: 12
                font.weight: 600
            }

            // The bands, rising from the middle both ways
            Row {
                id: cava

                readonly property int bands: 6

                Layout.alignment: Qt.AlignVCenter
                Layout.rightMargin: 4
                spacing: 2

                AudioLevels {
                    id: miniLevels

                    bands: cava.bands
                    running: mini.visible && player.playing
                }

                Repeater {
                    model: cava.bands

                    Rectangle {
                        required property int index

                        anchors.verticalCenter: parent.verticalCenter
                        width: 2
                        height: 2 + (miniLevels.levels[index] ?? 0) * 14
                        radius: 1
                        color: dashboard.accentColor
                    }
                }
            }
        }

        TapHandler {
            onTapped: player.playPause()
        }
    }
}
