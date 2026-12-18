pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameNotifications"

// Caelestia's status icons: sound (with the microphone), network, Bluetooth and battery stacked in one pill on a vertical bar. Each icon has
// its own popout in the bar's shared panel (Popout.qml, via `popoutParts` in frame.qml), shown beside it. Scroll over
// the sound icon to change the volume, click it to mute. The battery and Bluetooth hide on PCs without them;
// FrameNotifications sits at the end of the pill with its own popout.
Item {
    id: statusIcons

    required property BarBase bar
    readonly property Theme theme: bar.theme

    property int iconSize: 16
    property int itemSize: 30
    property int padding: 4
    property color pillColor: theme.colors.card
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
    iconFont.family: theme.bar.iconFont.family

    readonly property list<Item> popoutParts: [soundPart, networkPart, bluetoothPart, batteryPart, notificationsPart]
    // Whether Windows lists a Bluetooth adapter; BluetoothMonitor reads the radio as off on PCs without one
    property bool bluetoothPresent: false
    readonly property var primary: network.primary

    function volumeGlyph(volume: int, muted: bool): string {
        return muted ? "volume_off" : volume === 0 ? "volume_mute" : volume < 34 ? "volume_down" : volume < 67 ? "volume_down" : "volume_up"
    }

    readonly property string networkGlyph: primary.kind === "wifi" ? "wifi"
        : primary.kind === "ethernet" || primary.kind === "other" ? "lan" : primary.kind === "mobile" ? "signal_cellular_alt" : "signal_disconnected"
    readonly property bool online: primary.connectivity === "internet"

    readonly property string batteryGlyph: {
        const data = battery.data
        const percent = data?.percent ?? 0
        if (data?.charging)
            return "battery_charging_full"
        return percent >= 100 ? "battery_full" : `battery_${Math.round(percent * 6 / 100)}_bar`
    }

    implicitWidth: pill.implicitWidth
    implicitHeight: pill.implicitHeight

    AudioOutput {
        id: audio
    }

    AudioInput {
        id: microphone
    }

    NetworkConnections {
        id: network
    }

    WifiNetworks {
        id: wifi
    }

    BluetoothMonitor {
        id: bluetooth
    }

    BatteryMonitor {
        id: battery
    }

    Process {
        id: settings
    }

    // Looks once for a Bluetooth adapter
    Process {
        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            "(Get-PnpDevice -Class Bluetooth -PresentOnly -ErrorAction SilentlyContinue | Measure-Object).Count"]
        Component.onCompleted: run()
        onFinished: statusIcons.bluetoothPresent = parseInt(output) > 0
    }

    function openSettings(page: string) {
        settings.command = ["explorer.exe", "ms-settings:" + page]
        settings.start()
    }

    component Label: Text {
        color: statusIcons.textColor
        font.family: statusIcons.font.family
        font.pixelSize: statusIcons.font.pixelSize
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    component Glyph: Text {
        color: statusIcons.textColor
        font.family: statusIcons.iconFont.family
        font.pixelSize: statusIcons.iconSize
    }

    // One icon in the pill
    component Part: Item {
        id: part

        required property string glyph
        property color tint: statusIcons.textColor
        property Component popout

        implicitWidth: statusIcons.itemSize
        implicitHeight: statusIcons.itemSize

        Glyph {
            anchors.centerIn: parent
            text: part.glyph
            color: part.tint
        }
    }

    // A level from 0 to 100 to drag or scroll, with its icon (click to mute) or an app's picture, and its value
    component Level: RowLayout {
        id: level

        required property int value
        required property bool muted
        property string glyph
        property string image
        property string name
        // Smaller, with the name beside the icon, as each app's row
        property bool compact: false
        readonly property int button: compact ? 24 : 32

        signal moved(int value)
        signal iconClicked

        Layout.fillWidth: true
        Layout.preferredWidth: 280
        spacing: compact ? 8 : 10

        // The icon, as a round button that mutes
        Rectangle {
            implicitWidth: level.button
            implicitHeight: level.button
            radius: level.button / 2
            color: level.muted ? Qt.alpha(statusIcons.theme.colors.critical, 0.18)
                : iconHover.hovered ? statusIcons.theme.colors.hover : "transparent"
            Accessible.role: Accessible.Button
            Accessible.name: level.muted ? qsTr("Unmute %1").arg(level.name) : qsTr("Mute %1").arg(level.name)

            Glyph {
                anchors.centerIn: parent
                visible: level.image === ""
                text: level.glyph
                color: level.muted ? statusIcons.theme.colors.critical : statusIcons.textColor
                font.pixelSize: 18
            }
            Image {
                anchors.centerIn: parent
                visible: level.image !== ""
                width: level.compact ? 16 : 20
                height: width
                source: level.image
                sourceSize: Qt.size(40, 40)
                opacity: level.muted ? 0.4 : 1
            }
            HoverHandler {
                id: iconHover

                cursorShape: Qt.PointingHandCursor
            }
            TapHandler {
                onTapped: level.iconClicked()
            }
        }

        Label {
            Layout.preferredWidth: 80
            visible: level.compact
            text: level.name
            color: statusIcons.secondaryColor
            font.pixelSize: 11
        }

        Item {
            Layout.fillWidth: true
            implicitHeight: level.compact ? 18 : 24
            Accessible.role: Accessible.Slider
            Accessible.name: level.name

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: (trackArea.pressed || trackArea.containsMouse ? 8 : 6) - (level.compact ? 2 : 0)
                radius: height / 2
                color: statusIcons.trackColor

                Behavior on height {
                    NumberAnimation { duration: 120 }
                }

                // Up to the knob's middle, so the two meet wherever the knob is
                Rectangle {
                    width: Math.max(parent.height, knob.x + knob.width / 2)
                    height: parent.height
                    radius: height / 2
                    color: level.muted ? statusIcons.tertiaryColor : statusIcons.accentColor
                }
            }

            Rectangle {
                id: knob

                anchors.verticalCenter: parent.verticalCenter
                x: (parent.width - width) * level.value / 100
                width: (trackArea.pressed ? 16 : 14) - (level.compact ? 4 : 0)
                height: width
                radius: width / 2
                color: level.muted ? statusIcons.tertiaryColor : statusIcons.accentColor
            }

            MouseArea {
                id: trackArea

                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor

                function set(x: real) {
                    level.moved(Math.round(Math.max(0, Math.min(1, x / width)) * 100))
                }

                onPressed: mouse => set(mouse.x)
                onPositionChanged: mouse => {
                    if (pressed)
                        set(mouse.x)
                }
            }

            WheelHandler {
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: event => level.moved(Math.max(0, Math.min(100, level.value + (event.angleDelta.y > 0 ? 2 : -2))))
            }
        }

        Label {
            Layout.preferredWidth: 34
            horizontalAlignment: Text.AlignRight
            text: level.value + "%"
            color: statusIcons.secondaryColor
            font.pixelSize: 11
        }
    }

    // The device in use, which opens the list of the others to pick from
    component DevicePicker: ColumnLayout {
        id: picker

        required property var devices
        required property string current
        property bool open: false

        signal picked(string id)

        Layout.fillWidth: true
        spacing: 2

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 34
            radius: 10
            color: pickerHover.hovered && picker.devices.length > 1 ? statusIcons.theme.colors.hover : "transparent"
            Accessible.role: Accessible.ComboBox
            Accessible.name: picker.current

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 8
                spacing: 8

                Label {
                    Layout.fillWidth: true
                    text: picker.current || qsTr("No device")
                    color: statusIcons.secondaryColor
                }
                Glyph {
                    visible: picker.devices.length > 1
                    text: picker.open ? "expand_less" : "expand_more"
                    color: statusIcons.secondaryColor
                }
            }
            HoverHandler {
                id: pickerHover

                cursorShape: picker.devices.length > 1 ? Qt.PointingHandCursor : Qt.ArrowCursor
            }
            TapHandler {
                enabled: picker.devices.length > 1
                onTapped: picker.open = !picker.open
            }
        }

        Repeater {
            model: picker.open ? picker.devices : []

            delegate: Row {
                required property var modelData

                Layout.leftMargin: 8
                text: modelData.name
                current: modelData.current
                onClicked: {
                    picker.picked(modelData.id)
                    picker.open = false
                }
            }
        }
    }

    // A rounded block of the panel, around a part such as the output or the microphone
    component Section: Rectangle {
        default property alias content: sectionColumn.data

        Layout.fillWidth: true
        implicitWidth: sectionColumn.implicitWidth + 20
        implicitHeight: sectionColumn.implicitHeight + 20
        radius: 14
        color: Qt.alpha(statusIcons.textColor, 0.05)

        ColumnLayout {
            id: sectionColumn

            anchors.fill: parent
            anchors.margins: 10
            spacing: 6
        }
    }

    // A switch like Windows': a pill with a knob that slides right while on
    component Switch: Rectangle {
        id: toggle

        property bool on: false

        signal toggled

        implicitWidth: 40
        implicitHeight: 22
        radius: height / 2
        color: on ? statusIcons.accentColor : "transparent"
        border.width: on ? 0 : 1
        border.color: statusIcons.secondaryColor

        Rectangle {
            x: toggle.on ? toggle.width - width - 5 : 5
            anchors.verticalCenter: parent.verticalCenter
            width: 12
            height: 12
            radius: 6
            color: toggle.on ? statusIcons.textOnAccentColor : statusIcons.secondaryColor

            Behavior on x {
                NumberAnimation { duration: 150; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
            }
        }

        HoverHandler {
            cursorShape: Qt.PointingHandCursor
        }

        TapHandler {
            onTapped: toggle.toggled()
        }
    }

    // A row to click in a list, marked while `current`
    component Row: Rectangle {
        id: row

        required property string text
        property string detail: ""
        property bool current: false

        signal clicked

        Layout.fillWidth: true
        implicitWidth: rowLayout.implicitWidth + 20
        implicitHeight: 34
        radius: 10
        color: current ? Qt.alpha(statusIcons.accentColor, 0.18) : rowHover.hovered ? statusIcons.theme.colors.hover : "transparent"

        RowLayout {
            id: rowLayout

            anchors.fill: parent
            anchors.leftMargin: 10
            anchors.rightMargin: 10
            spacing: 10

            Label {
                Layout.fillWidth: true
                Layout.maximumWidth: 220
                text: row.text
                color: row.current ? statusIcons.accentColor : statusIcons.textColor
                font.weight: row.current ? 600 : 400
            }

            Label {
                visible: text !== ""
                text: row.detail
                color: statusIcons.tertiaryColor
                font.pixelSize: 11
            }
        }

        HoverHandler {
            id: rowHover

            cursorShape: Qt.PointingHandCursor
        }

        TapHandler {
            onTapped: row.clicked()
        }
    }

    component Header: RowLayout {
        id: header

        required property string title
        property string subtitle: ""

        Layout.fillWidth: true
        spacing: 10

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Label {
                text: header.title
                font.pixelSize: 14
                font.weight: 600
            }

            Label {
                Layout.maximumWidth: 240
                visible: text !== ""
                text: header.subtitle
                color: statusIcons.secondaryColor
            }
        }
    }

    component SettingsLink: Label {
        id: link

        required property string page

        Layout.topMargin: 4
        text: qsTr("More settings")
        color: linkHover.hovered ? statusIcons.accentColor : statusIcons.secondaryColor
        font.underline: linkHover.hovered

        HoverHandler {
            id: linkHover

            cursorShape: Qt.PointingHandCursor
        }

        TapHandler {
            onTapped: statusIcons.openSettings(link.page)
        }
    }

    Rectangle {
        id: pill

        anchors.centerIn: parent
        implicitWidth: column.implicitWidth + 2 * statusIcons.padding
        implicitHeight: column.implicitHeight + 2 * statusIcons.padding
        radius: width / 2
        color: statusIcons.pillColor

        Column {
            id: column

            anchors.centerIn: parent

            Part {
                id: soundPart

                glyph: statusIcons.volumeGlyph(audio.volume, audio.muted)
                tint: audio.muted ? statusIcons.tertiaryColor : statusIcons.textColor
                visible: audio.available

                TapHandler {
                    onTapped: audio.toggleMute()
                }

                WheelHandler {
                    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                    onWheel: event => audio.setVolume(Math.max(0, Math.min(100, audio.volume + (event.angleDelta.y > 0 ? 2 : -2))))
                }

                popout: Component {
                    ColumnLayout {
                        spacing: 10

                        // apps isn't read until asked; read each time the panel opens
                        Component.onCompleted: audio.refreshApps()

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Header {
                                title: qsTr("Sound")
                            }
                            Glyph {
                                text: "tune"
                                color: soundSettingsHover.hovered ? statusIcons.accentColor : statusIcons.secondaryColor
                                font.pixelSize: 18
                                Accessible.role: Accessible.Button
                                Accessible.name: qsTr("Sound settings")

                                HoverHandler {
                                    id: soundSettingsHover

                                    cursorShape: Qt.PointingHandCursor
                                }
                                TapHandler {
                                    onTapped: statusIcons.openSettings("sound")
                                }
                            }
                        }

                        // The output and the microphone in one block: each volume, then its device, which opens the others
                        Section {
                            Level {
                                name: qsTr("Volume")
                                value: audio.volume
                                muted: audio.muted
                                glyph: statusIcons.volumeGlyph(audio.volume, audio.muted)
                                onMoved: value => audio.setVolume(value)
                                onIconClicked: audio.toggleMute()
                            }
                            DevicePicker {
                                devices: audio.devices
                                current: audio.deviceName
                                onPicked: id => audio.setDevice(id)
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.topMargin: 4
                                Layout.bottomMargin: 4
                                implicitHeight: 1
                                visible: microphone.available
                                color: Qt.alpha(statusIcons.textColor, 0.08)
                            }
                            Level {
                                visible: microphone.available
                                name: qsTr("Microphone")
                                value: microphone.volume
                                muted: microphone.muted
                                glyph: microphone.muted ? "mic_off" : "mic"
                                onMoved: value => microphone.setVolume(value)
                                onIconClicked: microphone.toggleMute()
                            }
                            DevicePicker {
                                visible: microphone.available
                                devices: microphone.devices
                                current: microphone.deviceName
                                onPicked: id => microphone.setDevice(id)
                            }
                        }

                        // Each app playing sound, with its own volume, closed until its header is clicked
                        RowLayout {
                            id: appsHeader

                            property bool open: false

                            Layout.fillWidth: true
                            Layout.topMargin: 2
                            visible: audio.apps.length > 0
                            spacing: 4

                            Label {
                                Layout.fillWidth: true
                                text: qsTr("Apps · %1").arg(audio.apps.length)
                                color: appsHover.hovered ? statusIcons.textColor : statusIcons.tertiaryColor
                                font.pixelSize: 11
                            }
                            Glyph {
                                text: appsHeader.open ? "expand_less" : "expand_more"
                                color: appsHover.hovered ? statusIcons.textColor : statusIcons.tertiaryColor
                            }

                            HoverHandler {
                                id: appsHover

                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: appsHeader.open = !appsHeader.open
                            }
                        }
                        Section {
                            visible: appsHeader.open && audio.apps.length > 0

                            Repeater {
                                model: appsHeader.open ? audio.apps : []

                                delegate: Level {
                                    id: app

                                    required property var modelData

                                    compact: true
                                    name: modelData.name
                                    // apps isn't sent again after a change, so the row keeps its own
                                    value: modelData.volume
                                    muted: modelData.muted
                                    image: modelData.icon
                                    glyph: "music_note"
                                    onMoved: value => {
                                        app.value = value
                                        audio.setAppVolume(app.modelData.key, value)
                                    }
                                    onIconClicked: {
                                        app.muted = !app.muted
                                        audio.setAppMuted(app.modelData.key, app.muted)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Part {
                id: networkPart

                glyph: statusIcons.networkGlyph
                tint: statusIcons.online ? statusIcons.textColor : statusIcons.tertiaryColor

                popout: Component {
                    ColumnLayout {
                        spacing: 10

                        Header {
                            title: qsTr("Network")
                            subtitle: statusIcons.primary.kind === "none" ? qsTr("Not connected")
                                : statusIcons.primary.ssid || statusIcons.primary.name
                        }

                        GridLayout {
                            columns: 2
                            columnSpacing: 14
                            rowSpacing: 4
                            visible: statusIcons.primary.kind !== "none"

                            Repeater {
                                model: [
                                    qsTr("Type"), statusIcons.primary.kind === "wifi" ? "Wi-Fi"
                                        : statusIcons.primary.kind === "ethernet" ? "Ethernet" : statusIcons.primary.kind,
                                    qsTr("Internet"), statusIcons.online ? qsTr("Connected")
                                        : statusIcons.primary.connectivity === "local" ? qsTr("Local only") : qsTr("Limited"),
                                    qsTr("Adapter"), statusIcons.primary.adapter,
                                    qsTr("IP"), statusIcons.primary.ipAddress
                                ]

                                delegate: Label {
                                    required property string modelData
                                    required property int index

                                    Layout.maximumWidth: 200
                                    text: modelData
                                    color: index % 2 === 0 ? statusIcons.tertiaryColor : statusIcons.textColor
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            visible: wifi.available

                            Label {
                                Layout.fillWidth: true
                                text: "Wi-Fi"
                            }

                            Switch {
                                on: wifi.enabled
                                onToggled: wifi.setEnabled(!wifi.enabled)
                            }
                        }

                        SettingsLink {
                            page: "network"
                        }
                    }
                }
            }

            Part {
                id: bluetoothPart

                visible: statusIcons.bluetoothPresent
                glyph: "bluetooth"
                tint: !bluetooth.radioOn ? statusIcons.tertiaryColor
                    : bluetooth.connected.length > 0 ? statusIcons.accentColor : statusIcons.textColor

                popout: Component {
                    ColumnLayout {
                        spacing: 10

                        // Devices are only read while this shows
                        Component.onCompleted: bluetooth.watching = true
                        Component.onDestruction: bluetooth.watching = false

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 260

                            Header {
                                title: "Bluetooth"
                                subtitle: !bluetooth.radioOn ? qsTr("Off")
                                    : bluetooth.connected.length > 0 ? bluetooth.connected.join(", ") : qsTr("No devices connected")
                            }

                            Switch {
                                on: bluetooth.radioOn
                                enabled: !bluetooth.busy
                                onToggled: bluetooth.setRadio(!bluetooth.radioOn)
                            }
                        }

                        Repeater {
                            model: bluetooth.radioOn ? bluetooth.devices : []

                            delegate: Row {
                                required property var modelData

                                text: modelData.name
                                current: modelData.connected
                                detail: bluetooth.pending === modelData.address ? "…"
                                    : modelData.battery >= 0 ? `${modelData.battery}%` : ""
                                onClicked: {
                                    if (modelData.connected)
                                        bluetooth.disconnectDevice(modelData.address)
                                    else if (modelData.canConnect)
                                        bluetooth.connectDevice(modelData.address)
                                }
                            }
                        }

                        Label {
                            visible: bluetooth.error !== ""
                            text: bluetooth.error
                            color: statusIcons.theme.colors.critical
                        }

                        SettingsLink {
                            page: "bluetooth"
                        }
                    }
                }
            }

            Part {
                id: batteryPart

                visible: battery.available
                glyph: statusIcons.batteryGlyph
                tint: battery.data?.charging ? statusIcons.accentColor
                    : (battery.data?.percent ?? 100) <= 15 ? statusIcons.theme.colors.critical : statusIcons.textColor

                popout: Component {
                    ColumnLayout {
                        spacing: 6

                        Header {
                            title: qsTr("Battery")
                            subtitle: `${battery.data?.percent ?? 0}% · ${battery.data?.charging ? qsTr("Charging")
                                : battery.data?.pluggedIn ? qsTr("Plugged in") : qsTr("On battery")}`
                        }

                        Label {
                            visible: text !== ""
                            text: battery.data?.timeNatural ?? ""
                            color: statusIcons.secondaryColor
                        }

                        Label {
                            visible: battery.data?.health != null
                            text: qsTr("Health %1%").arg(Math.round(battery.data?.health ?? 0))
                            color: statusIcons.tertiaryColor
                        }

                        SettingsLink {
                            page: "batterysaver"
                        }
                    }
                }
            }

            Item {
                implicitWidth: statusIcons.itemSize
                implicitHeight: statusIcons.itemSize

                FrameNotifications {
                    id: notificationsPart

                    anchors.centerIn: parent
                    bar: statusIcons.bar
                }
            }
        }
    }
}
