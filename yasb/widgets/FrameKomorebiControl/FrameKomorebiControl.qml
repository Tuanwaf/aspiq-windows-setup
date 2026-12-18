pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"
import "whkdrc.js" as Whkdrc

// komorebi's state as a live drawing of the active workspace's layout on the bar: the accent colour while it runs, the warning colour while paused and the
// critical colour while stopped. Its version, workspace layout and buttons to start, stop, reload and pause it show in
// the bar's shared panel (Popout.qml, via `property Component popout`).
Item {
    id: control

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // The icon is a small drawing of the active workspace's layout, one tile per window (up to maxTiles)
    property int iconSize: 18
    property int maxTiles: 4
    // Arguments after komorebic for each button; --whkd, --masir and --bar also start or stop those with komorebi, as
    // chosen in the welcome guide's settings
    readonly property list<string> companions: ThemeSettings.komorebiWith.filter(name => ["whkd", "masir", "bar"].includes(name))
        .map(name => "--" + name)
    property list<string> startArgs: ["start", ...companions]
    property list<string> stopArgs: ["stop", ...companions]
    property list<string> pauseArgs: ["toggle-pause"]
    property color runningColor: theme.colors.accent
    property color pausedColor: theme.colors.warning
    property color stoppedColor: theme.colors.critical
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property font popupFont
    popupFont.family: theme.popup.font.family
    popupFont.pixelSize: 12

    readonly property bool running: komorebi.connected
    readonly property color stateColor: !running ? stoppedColor : komorebi.paused ? pausedColor : runningColor
    readonly property string stateText: !running ? qsTr("Stopped") : komorebi.paused ? qsTr("Paused") : qsTr("Running")
    readonly property var activeWorkspace: komorebi.workspaces.find(workspace => workspace.active) ?? null
    // The layout is always drawn with at least three tiles so its shape shows; tiles without a window are faint
    readonly property int windowCount: activeWorkspace?.windowCount ?? 0
    readonly property var layoutTiles: tiles(activeWorkspace?.layout ?? "BSP",
        Math.max(3, Math.min(maxTiles, windowCount)), activeWorkspace?.monocle ?? false,
        activeWorkspace?.tile ?? true)

    // komorebi's layout as tiles [x, y, width, height] in a unit square, for count windows
    function tiles(layout: string, count: int, monocle: bool, tiling: bool): var {
        if (monocle)
            return [[0, 0, 1, 1]]
        if (!tiling)
            return [[0, 0, 0.62, 0.62], [0.38, 0.38, 0.62, 0.62]]
        const strip = (x, y, w, h, n, across) => Array.from({ length: n }, (_, i) =>
            across ? [x + i * w / n, y, w / n, h] : [x, y + i * h / n, w, h / n])
        switch (layout) {
        case "Columns":
        case "Scrolling":
            return strip(0, 0, 1, 1, count, true)
        case "Rows":
            return strip(0, 0, 1, 1, count, false)
        case "VerticalStack":
            return [[0, 0, 0.5, 1], ...strip(0.5, 0, 0.5, 1, count - 1, false)]
        case "RightMainVerticalStack":
            return [[0.5, 0, 0.5, 1], ...strip(0, 0, 0.5, 1, count - 1, false)]
        case "HorizontalStack":
            return [[0, 0, 1, 0.5], ...strip(0, 0.5, 1, 0.5, count - 1, true)]
        case "UltrawideVerticalStack":
            if (count === 2)
                return strip(0, 0, 1, 1, 2, true)
            return [[0.25, 0, 0.5, 1], [0, 0, 0.25, 1], ...strip(0.75, 0, 0.25, 1, count - 2, false)]
        case "Grid": {
            const columns = Math.ceil(Math.sqrt(count))
            const rows = Math.ceil(count / columns)
            return Array.from({ length: count }, (_, i) =>
                [(i % columns) / columns, Math.floor(i / columns) / rows, 1 / columns, 1 / rows])
        }
        default: {
            // BSP: each window halves what is left, side by side, then one over the other
            const result = []
            let area = [0, 0, 1, 1]
            for (let i = 0; i < count; i++) {
                if (i === count - 1) {
                    result.push(area)
                } else if (i % 2 === 0) {
                    result.push([area[0], area[1], area[2] / 2, area[3]])
                    area = [area[0] + area[2] / 2, area[1], area[2] / 2, area[3]]
                } else {
                    result.push([area[0], area[1], area[2], area[3] / 2])
                    area = [area[0], area[1] + area[3] / 2, area[2], area[3] / 2]
                }
            }
            return result
        }
        }
    }

    // The layout drawn at a size: rounded tiles in the state's colour that glide to their new places
    component LayoutIcon: Item {
        id: layoutIcon

        property real size: control.iconSize
        // The active workspace by default; the layout picker draws others
        property var shape: control.layoutTiles
        property int filled: control.windowCount
        property color tint: control.stateColor
        readonly property real gap: Math.max(1.5, size * 0.1)

        implicitWidth: size
        implicitHeight: size

        Repeater {
            model: control.maxTiles

            delegate: Rectangle {
                id: tile

                required property int index
                readonly property var area: layoutIcon.shape[index] ?? null

                x: (area ? area[0] : 0.5) * layoutIcon.size + layoutIcon.gap / 2
                y: (area ? area[1] : 0.5) * layoutIcon.size + layoutIcon.gap / 2
                width: area ? Math.max(1, area[2] * layoutIcon.size - layoutIcon.gap) : 0
                height: area ? Math.max(1, area[3] * layoutIcon.size - layoutIcon.gap) : 0
                radius: Math.max(1.5, layoutIcon.size * 0.12)
                color: layoutIcon.tint
                opacity: !area ? 0 : index < layoutIcon.filled ? 1 : 0.3

                Behavior on x {
                    NumberAnimation { duration: 380; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.42, 1.67, 0.21, 0.9, 1, 1] }
                }
                Behavior on y {
                    NumberAnimation { duration: 380; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.42, 1.67, 0.21, 0.9, 1, 1] }
                }
                Behavior on width {
                    NumberAnimation { duration: 380; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.42, 1.67, 0.21, 0.9, 1, 1] }
                }
                Behavior on height {
                    NumberAnimation { duration: 380; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.42, 1.67, 0.21, 0.9, 1, 1] }
                }
                Behavior on opacity {
                    NumberAnimation { duration: 200 }
                }
                Behavior on color {
                    ColorAnimation { duration: 200 }
                }
            }
        }
    }
    // whkd's hotkeys, as amnweb's WHKD Hotkeys addon reads them: whkdrc in WHKD_CONFIG_HOME, or in .config in your user
    // folder. Shown under the buttons, grouped by the comments above them, with a filter
    readonly property string whkdPath: FileStore.resolve(`${Environment.value("WHKD_CONFIG_HOME") || "~/.config"}/whkdrc`)
    readonly property bool whkdInstalled: FileStore.exists(whkdPath)
    property var whkdFile: Whkdrc.parse("")
    // The filter field takes the keyboard, so the panel takes the focus while the hotkeys show
    property bool takesFocus: false
    // How the keys show, by whkd's name for them
    readonly property var keyLabels: ({
        escape: "Esc", capital: "Caps", prior: "PgUp", next: "PgDn", snapshot: "PrtSc", "return": "Enter",
        back: "Backspace", oem_1: ";", oem_2: "/", oem_3: "`", oem_4: "[", oem_5: "\\", oem_6: "]", oem_7: "'",
        oem_102: "\\", oem_plus: "+", oem_minus: "-", oem_comma: ",", oem_period: ".", left: "←", up: "↑",
        right: "→", down: "↓"
    })

    function keyLabel(key: string): string {
        const name = Whkdrc.keyName(key)
        return keyLabels[name] ?? (name.length === 1 ? name.toUpperCase()
            : name.charAt(0).toUpperCase() + name.slice(1).replace(/_/g, " "))
    }

    // The rows to show for a filter: each category's title, then its hotkeys, each with its keys and what it does,
    // the comment at the end of its line when it has one
    function hotkeyRows(filter: string): var {
        const words = filter.toLowerCase().split(/\s+/).filter(word => word !== "")
        const rows = []
        let section = -1
        for (const hotkey of whkdFile.hotkeys) {
            const comment = Whkdrc.commentOf(whkdFile.lines[hotkey.start]).replace(/^\s*#\s*/, "")
            const what = comment || hotkey.commands.map(entry => (entry.app ? entry.app + ": " : "") + entry.command).join(" · ")
            const title = whkdFile.sections[hotkey.section]
            const text = [title, what, ...hotkey.keys, ...hotkey.keys.map(keyLabel)].join(" ").toLowerCase()
            if (!words.every(word => text.includes(word)))
                continue
            if (hotkey.section !== section && title !== "")
                rows.push({ title: title, keys: [], what: "" })
            section = hotkey.section
            rows.push({ title: "", keys: hotkey.keys.map(keyLabel), what: what })
        }
        return rows
    }

    // How workspaces switch, for the workspace-slide tool (~/.config/workspace-slide), which reads this file on each
    // switch: "instant", as komorebi does, or "slide", Hyprland's swipe
    readonly property string slidePath: FileStore.resolve("~/.config/workspace-slide/style")
    readonly property bool slideInstalled: FileStore.exists(FileStore.resolve("~/.config/workspace-slide/workspace-slide.ps1"))
    property string switchStyle: (FileStore.exists(slidePath) ? FileStore.read(slidePath).trim() : "") || "slide"

    function setSwitchStyle(style: string) {
        if (FileStore.write(slidePath, style))
            switchStyle = style
    }

    property string version: ""
    // The layouts the picker offers, as komorebi names them
    property list<string> layouts: ["BSP", "VerticalStack", "RightMainVerticalStack", "HorizontalStack",
        "UltrawideVerticalStack", "Columns", "Rows", "Grid", "Scrolling"]

    function run(args: list<string>) {
        command.command = ["komorebic", ...args]
        command.run()
    }

    // Reload stops komorebi and starts it again, so it reads komorebi.json; komorebic reload-configuration only
    // reloads the old komorebi.ahk and komorebi.ps1. Start waits for the old process to end, for up to 10 seconds
    function restart() {
        command.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            `komorebic ${stopArgs.join(" ")}; $i = 0; `
            + "while ((Get-Process komorebi -ErrorAction SilentlyContinue) -and $i++ -lt 50) { Start-Sleep -Milliseconds 200 }; "
            + `komorebic ${startArgs.join(" ")}`]
        command.run()
    }

    property Component popout: Component {
        ColumnLayout {
            spacing: 10

            Component.onCompleted: versionCheck.run()

            RowLayout {
                spacing: 10

                LayoutIcon {
                    size: 28
                }

                ColumnLayout {
                    spacing: 0

                    Text {
                        text: "komorebi"
                        color: control.textColor
                        font.family: control.popupFont.family
                        font.pixelSize: 15
                        font.weight: 600
                    }

                    Text {
                        text: control.version || qsTr("Version unknown")
                        color: control.secondaryColor
                        font.family: control.popupFont.family
                        font.pixelSize: 11
                    }
                }
            }

            Text {
                text: control.stateText + (control.activeWorkspace ? ` · ${control.activeWorkspace.layout}` : "")
                color: control.stateColor
                font.family: control.popupFont.family
                font.pixelSize: 12
                font.weight: 600
            }

            // Layout picker: each layout drawn with three windows; a click gives it to the focused workspace
            GridLayout {
                Layout.alignment: Qt.AlignHCenter
                visible: control.running
                columns: 5
                columnSpacing: 4
                rowSpacing: 4

                Repeater {
                    model: control.layouts

                    delegate: Rectangle {
                        id: choice

                        required property string modelData
                        readonly property bool current: control.activeWorkspace?.layout === modelData
                            && !(control.activeWorkspace?.monocle ?? false)

                        implicitWidth: 34
                        implicitHeight: 34
                        radius: 10
                        color: current ? Qt.alpha(control.runningColor, 0.18) : choiceHover.hovered
                            ? control.theme.colors.controlHover : "transparent"

                        LayoutIcon {
                            anchors.centerIn: parent
                            size: 20
                            shape: control.tiles(choice.modelData, 3, false, true)
                            filled: 3
                            tint: choice.current ? control.runningColor : control.secondaryColor
                        }

                        HoverHandler {
                            id: choiceHover

                            cursorShape: Qt.PointingHandCursor
                        }

                        TapHandler {
                            enabled: !choice.current
                            // BSP is bsp, VerticalStack is vertical-stack
                            onTapped: control.run(["change-layout",
                                choice.modelData.replace(/([a-z])([A-Z])/g, "$1-$2").toLowerCase()])
                        }
                    }
                }
            }

            GridLayout {
                columns: 2
                columnSpacing: 6
                rowSpacing: 6

                Repeater {
                    model: [
                        { label: qsTr("Start"), args: control.startArgs, enabled: !control.running },
                        { label: qsTr("Stop"), args: control.stopArgs, enabled: control.running },
                        { label: qsTr("Reload"), args: null, enabled: control.running },
                        { label: komorebi.paused ? qsTr("Resume") : qsTr("Pause"), args: control.pauseArgs,
                            enabled: control.running }
                    ]

                    delegate: Rectangle {
                        id: button

                        required property var modelData
                        readonly property bool usable: modelData.enabled && !command.running

                        Layout.fillWidth: true
                        implicitWidth: 92
                        implicitHeight: 30
                        radius: 8
                        color: !usable ? "transparent" : press.pressed ? control.theme.colors.controlPressed
                            : hover.hovered ? control.theme.colors.controlHover : control.theme.colors.control
                        border.width: 1
                        border.color: control.theme.colors.controlBorder
                        opacity: usable ? 1 : 0.45

                        Text {
                            anchors.centerIn: parent
                            text: button.modelData.label
                            color: control.textColor
                            font.family: control.popupFont.family
                            font.pixelSize: 12
                        }

                        HoverHandler {
                            id: hover

                            enabled: button.usable
                            cursorShape: Qt.PointingHandCursor
                        }

                        TapHandler {
                            id: press

                            enabled: button.usable
                            onTapped: button.modelData.args ? control.run(button.modelData.args) : control.restart()
                        }
                    }
                }
            }

            // Workspace switch: instant, as komorebi does, or Hyprland's slide; a sliding pill marks the choice
            ColumnLayout {
                Layout.fillWidth: true
                visible: control.slideInstalled
                spacing: 6

                Text {
                    text: qsTr("Workspace switch")
                    color: control.secondaryColor
                    font.family: control.popupFont.family
                    font.pixelSize: 12
                    font.weight: 600
                }

                Rectangle {
                    id: switchToggle

                    readonly property var choices: [
                        { style: "instant", label: qsTr("Instant"), icon: "bolt" },
                        { style: "slide", label: qsTr("Hyprland"), icon: "swipe" }
                    ]
                    readonly property int chosen: control.switchStyle === "instant" ? 0 : 1

                    Layout.fillWidth: true
                    implicitWidth: 190
                    implicitHeight: 32
                    radius: 9
                    color: control.theme.colors.control
                    border.width: 1
                    border.color: control.theme.colors.controlBorder

                    Rectangle {
                        x: 3 + switchToggle.chosen * (switchToggle.width - 6) / 2
                        y: 3
                        width: (switchToggle.width - 6) / 2
                        height: switchToggle.height - 6
                        radius: 7
                        color: Qt.alpha(control.runningColor, 0.22)
                        border.width: 1
                        border.color: Qt.alpha(control.runningColor, 0.45)

                        Behavior on x {
                            NumberAnimation { duration: 260; easing.type: Easing.OutCubic }
                        }
                    }

                    Row {
                        anchors.fill: parent
                        anchors.margins: 3

                        Repeater {
                            model: switchToggle.choices

                            delegate: Item {
                                id: option

                                required property var modelData
                                required property int index
                                readonly property bool current: switchToggle.chosen === index

                                width: (switchToggle.width - 6) / 2
                                height: switchToggle.height - 6

                                Row {
                                    anchors.centerIn: parent
                                    spacing: 5

                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: option.modelData.icon
                                        color: option.current ? control.textColor : control.secondaryColor
                                        font.family: control.theme.popup.iconFont.family
                                        font.pixelSize: 15
                                    }
                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: option.modelData.label
                                        color: option.current ? control.textColor : control.secondaryColor
                                        font.family: control.popupFont.family
                                        font.pixelSize: 12
                                        font.weight: option.current ? 600 : 400
                                    }
                                }

                                HoverHandler {
                                    enabled: !option.current
                                    cursorShape: Qt.PointingHandCursor
                                }
                                TapHandler {
                                    enabled: !option.current
                                    onTapped: control.setSwitchStyle(option.modelData.style)
                                }
                            }
                        }
                    }
                }
            }

            // whkd's hotkeys, closed until the header is clicked; the file is read each time they open
            ColumnLayout {
                id: hotkeys

                property bool open: false
                readonly property var rows: open ? control.hotkeyRows(filterField.text) : []

                Layout.fillWidth: true
                Layout.preferredWidth: open ? 340 : -1
                visible: control.whkdInstalled
                spacing: 8

                onOpenChanged: {
                    control.takesFocus = open
                    if (open) {
                        control.whkdFile = Whkdrc.parse(FileStore.read(control.whkdPath).replace(/\r\n/g, "\n"))
                        // Once the panel's window has the focus
                        Qt.callLater(() => filterField.forceActiveFocus())
                    }
                }
                Component.onDestruction: control.takesFocus = false

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    Text {
                        Layout.fillWidth: true
                        text: qsTr("whkd hotkeys")
                        color: hotkeysHover.hovered ? control.textColor : control.secondaryColor
                        font.family: control.popupFont.family
                        font.pixelSize: 12
                        font.weight: 600
                    }
                    Text {
                        text: hotkeys.open ? "expand_less" : "expand_more"
                        color: hotkeysHover.hovered ? control.textColor : control.secondaryColor
                        font.family: control.theme.popup.iconFont.family
                        font.pixelSize: 18
                    }

                    HoverHandler {
                        id: hotkeysHover

                        cursorShape: Qt.PointingHandCursor
                    }
                    TapHandler {
                        onTapped: hotkeys.open = !hotkeys.open
                    }
                }

                // What whkd can't read, as amnweb's addon reports it
                Text {
                    Layout.fillWidth: true
                    visible: hotkeys.open && control.whkdFile.problem !== null
                    text: {
                        const found = control.whkdFile.problem
                        return !found ? "" : found.kind === "shell" ? qsTr("whkd won't start without a .shell line.")
                            : found.kind === "none" ? qsTr("whkd won't start without a hotkey for every app.")
                            : found.kind === "key" ? qsTr("whkd has no key named \"%1\", on line %2.").arg(found.key).arg(found.line)
                            : qsTr("whkd ignores everything from line %1 on.").arg(found.line)
                    }
                    wrapMode: Text.Wrap
                    color: control.pausedColor
                    font.family: control.popupFont.family
                    font.pixelSize: 11
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: hotkeys.open
                    implicitHeight: 30
                    radius: 8
                    color: Qt.alpha(control.textColor, 0.07)

                    TextInput {
                        id: filterField

                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        verticalAlignment: TextInput.AlignVCenter
                        clip: true
                        color: control.textColor
                        selectionColor: control.runningColor
                        font.family: control.popupFont.family
                        font.pixelSize: 12
                        Keys.onEscapePressed: text === "" ? hotkeys.open = false : clear()
                    }
                    Text {
                        anchors.left: parent.left
                        anchors.leftMargin: 10
                        anchors.verticalCenter: parent.verticalCenter
                        visible: filterField.text === ""
                        text: qsTr("Filter by key, command or category")
                        color: control.theme.colors.textTertiary
                        font.family: control.popupFont.family
                        font.pixelSize: 12
                    }
                }

                ListView {
                    id: hotkeyList

                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(contentHeight, 360)
                    visible: hotkeys.open
                    clip: true
                    spacing: 2
                    boundsBehavior: Flickable.StopAtBounds
                    model: hotkeys.rows

                    delegate: Item {
                        id: hotkeyRow

                        required property var modelData

                        width: ListView.view.width
                        implicitHeight: modelData.title !== "" ? 28 : 24

                        // A category's title
                        Text {
                            anchors.left: parent.left
                            anchors.bottom: parent.bottom
                            anchors.bottomMargin: 3
                            visible: hotkeyRow.modelData.title !== ""
                            text: hotkeyRow.modelData.title
                            color: control.runningColor
                            font.family: control.popupFont.family
                            font.pixelSize: 11
                            font.weight: 600
                        }

                        // A hotkey: its keys as keycaps, then what it does
                        RowLayout {
                            anchors.fill: parent
                            visible: hotkeyRow.modelData.title === ""
                            spacing: 8

                            Row {
                                Layout.alignment: Qt.AlignVCenter
                                spacing: 3

                                Repeater {
                                    model: hotkeyRow.modelData.keys

                                    delegate: Rectangle {
                                        id: cap

                                        required property string modelData

                                        width: Math.max(20, capText.implicitWidth + 10)
                                        height: 20
                                        radius: 5
                                        color: Qt.alpha(control.textColor, 0.09)
                                        border.width: 1
                                        border.color: Qt.alpha(control.textColor, 0.14)

                                        Text {
                                            id: capText

                                            anchors.centerIn: parent
                                            text: cap.modelData
                                            color: control.textColor
                                            font.family: control.popupFont.family
                                            font.pixelSize: 11
                                        }
                                    }
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                text: hotkeyRow.modelData.what
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: control.secondaryColor
                                font.family: control.popupFont.family
                                font.pixelSize: 11
                            }
                        }
                    }
                }

                Text {
                    visible: hotkeys.open && hotkeys.rows.length === 0
                    text: control.whkdFile.hotkeys.length === 0 ? qsTr("No hotkeys in whkdrc") : qsTr("No hotkey matches")
                    color: control.theme.colors.textTertiary
                    font.family: control.popupFont.family
                    font.pixelSize: 11
                }

                // The file in the editor, and whkd started again so it reads it
                RowLayout {
                    Layout.fillWidth: true
                    visible: hotkeys.open
                    spacing: 6

                    Repeater {
                        model: [
                            { label: qsTr("Edit whkdrc"), act: () => whkdEditor.start() },
                            { label: qsTr("Restart whkd"), act: () => whkdRestart.run() }
                        ]

                        delegate: Rectangle {
                            id: whkdButton

                            required property var modelData

                            Layout.fillWidth: true
                            implicitHeight: 28
                            radius: 8
                            color: whkdButtonHover.hovered ? control.theme.colors.controlHover : control.theme.colors.control
                            border.width: 1
                            border.color: control.theme.colors.controlBorder

                            Text {
                                anchors.centerIn: parent
                                text: whkdButton.modelData.label
                                color: control.textColor
                                font.family: control.popupFont.family
                                font.pixelSize: 12
                            }
                            HoverHandler {
                                id: whkdButtonHover

                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: whkdButton.modelData.act()
                            }
                        }
                    }
                }
            }
        }
    }

    Process {
        id: whkdEditor

        command: ["notepad.exe", control.whkdPath]
    }

    // As amnweb's addon does: whkd closed and started again, hidden
    Process {
        id: whkdRestart

        command: ["powershell.exe", "-NoProfile", "-WindowStyle", "Hidden", "-Command",
            "Stop-Process -Name whkd -Force -ErrorAction SilentlyContinue; Start-Process whkd -WindowStyle Hidden"]
    }

    // Hidden without komorebi: shown once it runs or komorebic answers
    readonly property bool installed: running || version !== ""

    implicitWidth: installed ? icon.implicitWidth : 0
    implicitHeight: installed ? icon.implicitHeight + 8 : 0
    visible: installed
    Component.onCompleted: versionCheck.run()

    KomorebiWorkspacesModel {
        id: komorebi

        screenName: control.bar?.screenName ?? ""
    }

    Process {
        id: command
    }

    Process {
        id: versionCheck

        command: ["komorebic", "--version"]
        onOutputChanged: control.version = output.split("\n")[0].trim()
    }

    LayoutIcon {
        id: icon

        anchors.centerIn: parent
    }
}
