pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb

// What a right-click shows in the bar's shared panel for an app, from the app bar or the active window: its name and
// program; its memory, processes and windows, when it started and its file; what the app itself offers (a new or private window for browsers, Windows Terminal's
// profiles, File Explorer's folders, emptying the Recycle Bin, from TaskbarApps' jump list); its windows, to switch
// to or close; and buttons to pin it, open its folder, close it or end all its processes.
ColumnLayout {
    id: info

    // The TaskbarApps the app comes from, and its row there; null for an app it doesn't list
    required property TaskbarApps service
    required property var app
    // Used when there's no row, and for its program
    property string name: ""
    property string icon: ""
    property string process: ""
    property int panelWidth: 280
    // Pin and unpin, from the app bar only
    property bool pinnable: false
    property color textColor
    property color secondaryColor
    property string fontFamily
    property string iconFamily
    // At most this many of the app's own items, such as Windows Terminal's profiles, and of its windows
    property int maxItems: 8

    readonly property var windows: app?.windows ?? []
    readonly property string program: process || windows[0]?.process || ""
    readonly property string appId: app?.id ?? ""
    // An app the tracker can't tell apart can't be pinned or started
    readonly property bool known: appId !== "" && !appId.startsWith("window:")
    readonly property var jump: known ? service.jumpList(appId) : ({ name: "", items: [] })
    readonly property var items: (jump.items ?? []).slice(0, maxItems)
    property var stats: ({})
    // A program's name is a file name; anything else isn't passed to PowerShell or taskkill
    readonly property bool safeProgram: /^[\w .()+\-]+$/.test(program)
    // End task asks for a second click, as it loses what isn't saved
    property bool confirmingEnd: false

    function size(bytes: real): string {
        return bytes >= 1073741824 ? (bytes / 1073741824).toFixed(1) + " GB" : Math.round(bytes / 1048576) + " MB"
    }

    function glyphFor(kind: string): string {
        return ({ window: "open_in_new", private: "visibility_off", profile: "terminal", folder: "folder",
            explorer: "folder_open", recycleBin: "delete" })[kind] ?? "arrow_outward"
    }

    spacing: 10

    // Its processes, by its program's name, once each time the panel shows it
    Process {
        id: details

        format: "json"
        onFinished: info.stats = data ?? {}
    }
    Process {
        id: reveal
    }
    Process {
        id: endTask
    }
    Timer {
        id: endTimeout
        interval: 3000
        onTriggered: info.confirmingEnd = false
    }
    Component.onCompleted: {
        if (!safeProgram)
            return
        const base = program.replace(/\.exe$/i, "")
        details.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            `$p = @(Get-Process -Name '${base}' -ErrorAction SilentlyContinue); `
            // Another user's processes hide their file and start
            + "$s = ($p | Where-Object StartTime | Sort-Object StartTime | Select-Object -First 1).StartTime; "
            + "[pscustomobject]@{ path = ($p | Where-Object Path | Select-Object -First 1).Path; "
            + "memory = ($p | Measure-Object WorkingSet64 -Sum).Sum; count = $p.Count; "
            + "started = if ($s) { $s.ToString('g') } else { '' } } | ConvertTo-Json -Compress"]
        details.run()
    }

    // One line of the panel, as in a menu: an icon, an emoji or a glyph, its text, and a button at its end shown
    // while the pointer is on it
    component MenuRow: Rectangle {
        id: row

        property string glyph: ""
        property string image: ""
        property string iconText: ""
        property string label
        property bool strong: false
        property string endGlyph: ""
        signal tapped
        signal endTapped

        Layout.fillWidth: true
        implicitHeight: 32
        radius: 8
        color: rowHover.hovered ? Qt.alpha(info.textColor, 0.08) : "transparent"
        Accessible.role: Accessible.MenuItem
        Accessible.name: label

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 8
            anchors.rightMargin: 4
            spacing: 10

            Item {
                implicitWidth: 18
                implicitHeight: 18

                Image {
                    anchors.fill: parent
                    visible: row.image !== ""
                    source: row.image
                    sourceSize: Qt.size(18, 18)
                    smooth: true
                }
                Text {
                    anchors.centerIn: parent
                    visible: row.image === ""
                    text: row.iconText || row.glyph
                    color: info.secondaryColor
                    font.family: row.iconText ? info.fontFamily : info.iconFamily
                    font.pixelSize: row.iconText ? 14 : 18
                }
            }
            Text {
                Layout.fillWidth: true
                text: row.label
                elide: Text.ElideRight
                color: info.textColor
                font.family: info.fontFamily
                font.pixelSize: 12
                font.weight: row.strong ? 600 : 400
            }
            Rectangle {
                implicitWidth: 24
                implicitHeight: 24
                radius: 12
                visible: row.endGlyph !== "" && rowHover.hovered
                color: Qt.alpha(info.textColor, endHover.hovered ? 0.18 : 0.08)

                Text {
                    anchors.centerIn: parent
                    text: row.endGlyph
                    color: info.textColor
                    font.family: info.iconFamily
                    font.pixelSize: 16
                }
                HoverHandler {
                    id: endHover
                }
                TapHandler {
                    onTapped: row.endTapped()
                }
            }
        }
        HoverHandler {
            id: rowHover
            cursorShape: Qt.PointingHandCursor
        }
        // Not on the end button, which has its own
        TapHandler {
            onTapped: (point) => {
                if (!(endHover.hovered && row.endGlyph !== ""))
                    row.tapped()
            }
        }
    }

    component Action: Rectangle {
        id: action

        required property string glyph
        required property string label
        signal tapped

        implicitWidth: actionRow.implicitWidth + 20
        implicitHeight: 30
        radius: 15
        color: Qt.alpha(info.textColor, actionHover.hovered ? 0.16 : 0.07)
        Accessible.role: Accessible.Button
        Accessible.name: label

        RowLayout {
            id: actionRow

            anchors.centerIn: parent
            spacing: 6

            Text {
                text: action.glyph
                color: info.textColor
                font.family: info.iconFamily
                font.pixelSize: 16
            }
            Text {
                text: action.label
                color: info.textColor
                font.family: info.fontFamily
                font.pixelSize: 12
            }
        }
        HoverHandler {
            id: actionHover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: action.tapped()
        }
    }

    RowLayout {
        Layout.preferredWidth: info.panelWidth
        spacing: 10

        Image {
            Layout.preferredWidth: 32
            Layout.preferredHeight: 32
            source: info.app?.icon || info.icon
            sourceSize: Qt.size(32, 32)
            smooth: true
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: info.jump.name || info.app?.name || info.name || info.program
                elide: Text.ElideRight
                color: info.textColor
                font.family: info.fontFamily
                font.pixelSize: 14
                font.weight: 600
            }
            Text {
                Layout.fillWidth: true
                text: info.program + (info.app?.pinned ? " · " + qsTr("pinned") : "")
                elide: Text.ElideRight
                color: info.secondaryColor
                font.family: info.fontFamily
                font.pixelSize: 12
            }
        }
    }

    // Memory, processes and windows side by side
    RowLayout {
        Layout.preferredWidth: info.panelWidth
        spacing: 6

        Repeater {
            model: [
                { label: qsTr("Memory"), value: info.stats.memory ? info.size(info.stats.memory) : "–" },
                { label: qsTr("Processes"), value: info.stats.count ? String(info.stats.count) : "–" },
                { label: qsTr("Windows"), value: String(info.windows.length) }
            ]

            delegate: Rectangle {
                id: tile

                required property var modelData

                Layout.fillWidth: true
                Layout.preferredWidth: 1
                implicitHeight: 48
                radius: 10
                color: Qt.alpha(info.textColor, 0.06)

                Column {
                    anchors.centerIn: parent
                    spacing: 1

                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: tile.modelData.value
                        color: info.textColor
                        font.family: info.fontFamily
                        font.pixelSize: 14
                        font.weight: 600
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: tile.modelData.label
                        color: info.secondaryColor
                        font.family: info.fontFamily
                        font.pixelSize: 10
                    }
                }
            }
        }
    }

    // When it started and its file
    GridLayout {
        Layout.preferredWidth: info.panelWidth
        Layout.leftMargin: 4
        visible: (info.stats.started ?? "") !== "" || (info.stats.path ?? "") !== ""
        columns: 2
        columnSpacing: 12
        rowSpacing: 4

        Text {
            visible: (info.stats.started ?? "") !== ""
            text: qsTr("Started")
            color: info.secondaryColor
            font.family: info.fontFamily
            font.pixelSize: 11
        }
        Text {
            Layout.fillWidth: true
            visible: (info.stats.started ?? "") !== ""
            text: info.stats.started ?? ""
            color: info.textColor
            font.family: info.fontFamily
            font.pixelSize: 11
        }
        Text {
            visible: (info.stats.path ?? "") !== ""
            text: qsTr("File")
            color: info.secondaryColor
            font.family: info.fontFamily
            font.pixelSize: 11
        }
        Text {
            Layout.fillWidth: true
            visible: (info.stats.path ?? "") !== ""
            text: info.stats.path ?? ""
            elide: Text.ElideMiddle
            color: info.textColor
            font.family: info.fontFamily
            font.pixelSize: 11
        }
    }

    // What the app offers
    ColumnLayout {
        Layout.preferredWidth: info.panelWidth
        visible: info.items.length > 0
        spacing: 0

        Repeater {
            model: info.items

            delegate: MenuRow {
                required property var modelData

                image: modelData.icon ?? ""
                iconText: modelData.iconText ?? ""
                glyph: info.glyphFor(modelData.kind)
                label: modelData.kind !== "recycleBin" ? modelData.text
                    : modelData.items > 0 ? qsTr("Empty · %1 items, %2").arg(modelData.items).arg(info.size(modelData.bytes))
                    : qsTr("The Recycle Bin is empty")
                onTapped: {
                    if (modelData.kind !== "recycleBin")
                        info.service.launch(modelData.target, modelData.arguments)
                    else if (modelData.items > 0)
                        info.service.emptyRecycleBin()
                }
            }
        }
    }

    // Its windows, when there's more than one: click to switch, the cross to close
    ColumnLayout {
        Layout.preferredWidth: info.panelWidth
        visible: info.windows.length > 1
        spacing: 0

        Text {
            Layout.leftMargin: 8
            Layout.bottomMargin: 2
            text: qsTr("Windows")
            color: info.secondaryColor
            font.family: info.fontFamily
            font.pixelSize: 11
            font.weight: 600
        }
        Repeater {
            model: info.windows.slice(0, info.maxItems)

            delegate: MenuRow {
                required property var modelData

                image: modelData.icon || (info.app?.icon ?? "")
                label: modelData.title
                strong: modelData.active
                endGlyph: "close"
                onTapped: info.service.focus(modelData.hwnd)
                onEndTapped: info.service.close(modelData.hwnd)
            }
        }
    }

    Flow {
        Layout.preferredWidth: info.panelWidth
        spacing: 6

        Action {
            visible: info.pinnable && info.known
            glyph: info.app?.pinned ? "keep_off" : "keep"
            label: info.app?.pinned ? qsTr("Unpin") : qsTr("Pin")
            onTapped: info.app.pinned ? info.service.unpin(info.appId) : info.service.pin(info.appId)
        }
        Action {
            visible: (info.stats.path ?? "") !== ""
            glyph: "folder_open"
            label: qsTr("Folder")
            onTapped: {
                reveal.command = ["explorer.exe", "/select," + info.stats.path]
                reveal.run()
            }
        }
        Action {
            visible: info.windows.length > 0
            glyph: "close"
            label: info.windows.length > 1 ? qsTr("Close all") : qsTr("Close")
            onTapped: {
                for (const window of info.windows)
                    info.service.close(window.hwnd)
            }
        }
        // Every process of the program, with the ones they started, at once
        Action {
            visible: info.program !== "" && info.safeProgram
            glyph: "dangerous"
            label: info.confirmingEnd ? qsTr("Click again to end") : qsTr("End task")
            onTapped: {
                if (!info.confirmingEnd) {
                    info.confirmingEnd = true
                    endTimeout.restart()
                    return
                }
                info.confirmingEnd = false
                endTask.command = ["taskkill.exe", "/F", "/T", "/IM",
                    /\.exe$/i.test(info.program) ? info.program : info.program + ".exe"]
                endTask.run()
            }
        }
    }
}
