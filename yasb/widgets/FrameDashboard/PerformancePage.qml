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

// Customised performance tab, after Caelestia's: CPU and GPU cards with their usage in a badge and their last minute,
// memory and storage as rings, and the network with its last minute and this session's totals
GridLayout {
    id: page

    // FrameDashboard, which holds the settings and services this page reads
    required property var dashboard
    readonly property var monitors: dashboard.services.monitors
    readonly property var cpu: monitors.item?.cpu.data
    readonly property var gpu: monitors.item?.gpu.data
    readonly property var memory: monitors.item?.memory.data
    readonly property var network: monitors.item?.network.data
    readonly property var cpuSensor: dashboard.sensors.cpu
    readonly property var gpuSensor: dashboard.sensors.gpu

    // The system drive, read once a minute while this tab shows: { used, free } in bytes
    Process {
        id: storage

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
            "$d = Get-PSDrive ($env:SystemDrive.TrimEnd(':')); @{ used = [double]$d.Used; free = [double]$d.Free } | ConvertTo-Json -Compress"]
        format: "json"
        interval: 60000
        active: page.visible
    }
    readonly property real storageUsed: storage.data?.used ?? 0
    readonly property real storageTotal: (storage.data?.used ?? 0) + (storage.data?.free ?? 0)

    component Card: Rectangle {
        color: page.dashboard.cardColor
        radius: page.dashboard.cardRadius
    }

    component Label: Text {
        color: page.dashboard.textColor
        font.family: page.dashboard.font.family
        font.pixelSize: page.dashboard.font.pixelSize
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    component Icon: Text {
        color: page.dashboard.accentColor
        font.family: page.dashboard.iconFont.family
        font.pixelSize: 18
    }

    // An icon in a soft rounded square
    component IconTile: Rectangle {
        property alias glyph: tileIcon.text

        implicitWidth: 34
        implicitHeight: 34
        radius: 11
        color: Qt.alpha(page.dashboard.accentColor, 0.14)

        Icon {
            id: tileIcon

            anchors.centerIn: parent
            font.pixelSize: 19
        }
    }

    // A processor: its icon, name and model, its usage in a badge, a line of readings and its last minute
    component Chip: Card {
        id: chip

        required property string glyph
        required property string title
        property string subtitle
        // 0 to 100
        required property real value
        property string details
        // °C, or 0 when unknown
        property real temp: 0
        property list<real> history: []

        implicitWidth: 300
        implicitHeight: chipColumn.implicitHeight + 32

        ColumnLayout {
            id: chipColumn

            anchors.fill: parent
            anchors.margins: 16
            spacing: 12

            RowLayout {
                spacing: 10

                IconTile {
                    Layout.alignment: Qt.AlignTop
                    glyph: chip.glyph
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignTop
                    spacing: 0

                    Label {
                        Layout.fillWidth: true
                        text: chip.title
                        font.pixelSize: 15
                        font.weight: 700
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: text !== ""
                        text: chip.subtitle
                        color: page.dashboard.tertiaryColor
                        font.pixelSize: 11
                    }
                }

                // The usage in a soft rounded badge
                Rectangle {
                    Layout.alignment: Qt.AlignTop
                    implicitWidth: Math.max(72, usage.implicitWidth + 24)
                    implicitHeight: 54
                    radius: 18
                    color: Qt.alpha(page.dashboard.accentColor, 0.14)

                    ColumnLayout {
                        anchors.centerIn: parent
                        spacing: -2

                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("Usage")
                            color: page.dashboard.tertiaryColor
                            font.pixelSize: 9
                            font.weight: 600
                            font.letterSpacing: 1
                        }
                        Label {
                            id: usage

                            Layout.alignment: Qt.AlignHCenter
                            text: `${Math.round(chip.value)}%`
                            font.pixelSize: 22
                            font.weight: 700
                        }
                    }
                }
            }

            // The temperature as a thin bar when a sensor gives it, else the readings
            RowLayout {
                spacing: 8

                Icon {
                    text: chip.temp > 0 ? "device_thermostat" : "info"
                    color: page.dashboard.tertiaryColor
                    font.pixelSize: 15
                }
                Label {
                    text: chip.temp > 0 ? `${Math.round(chip.temp)} °C` : chip.details
                    color: page.dashboard.secondaryColor
                    font.pixelSize: 12
                }
                Rectangle {
                    Layout.fillWidth: true
                    visible: chip.temp > 0
                    implicitHeight: 4
                    radius: 2
                    color: page.dashboard.trackColor

                    Rectangle {
                        width: parent.width * Math.min(1, chip.temp / 100)
                        height: parent.height
                        radius: 2
                        color: chip.temp >= 85 ? page.dashboard.theme.colors.critical : page.dashboard.accentColor
                    }
                }
                Item {
                    Layout.fillWidth: true
                    visible: chip.temp <= 0
                }
            }

            Item {
                Layout.fillHeight: true
            }

            HistoryGraph {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                visible: chip.history.length > 1
                values: chip.history
                lineColor: page.dashboard.accentColor
                grid: false
            }
        }
    }

    // A share of something as a ring with the value in the middle, its name above and the amounts below
    component Ring: Card {
        id: ring

        required property string glyph
        required property string title
        // 0 to 100
        required property real value
        property string amounts

        implicitWidth: 200
        implicitHeight: ringColumn.implicitHeight + 32

        ColumnLayout {
            id: ringColumn

            anchors.fill: parent
            anchors.margins: 16
            spacing: 10

            RowLayout {
                spacing: 8

                Icon {
                    text: ring.glyph
                }
                Label {
                    text: ring.title
                    font.pixelSize: 15
                    font.weight: 700
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitWidth: 120
                implicitHeight: 120

                Item {
                    id: dial

                    readonly property real size: Math.min(parent.width, parent.height, 140)

                    anchors.centerIn: parent
                    width: size
                    height: size

                    Shape {
                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer

                        ShapePath {
                            fillColor: "transparent"
                            strokeColor: page.dashboard.trackColor
                            strokeWidth: 9
                            capStyle: ShapePath.RoundCap

                            PathAngleArc {
                                centerX: dial.size / 2; centerY: dial.size / 2
                                radiusX: dial.size / 2 - 6; radiusY: dial.size / 2 - 6
                                startAngle: 135; sweepAngle: 270
                            }
                        }
                        ShapePath {
                            fillColor: "transparent"
                            strokeColor: page.dashboard.accentColor
                            strokeWidth: 9
                            capStyle: ShapePath.RoundCap

                            PathAngleArc {
                                centerX: dial.size / 2; centerY: dial.size / 2
                                radiusX: dial.size / 2 - 6; radiusY: dial.size / 2 - 6
                                startAngle: 135
                                sweepAngle: 270 * Math.max(0.003, Math.min(100, ring.value) / 100)

                                Behavior on sweepAngle {
                                    NumberAnimation { duration: 400; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        spacing: -2

                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: `${Math.round(ring.value)}%`
                            font.pixelSize: 26
                            font.weight: 700
                        }
                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: qsTr("Used")
                            color: page.dashboard.tertiaryColor
                            font.pixelSize: 11
                        }
                    }
                }
            }

            Label {
                Layout.alignment: Qt.AlignHCenter
                text: ring.amounts
                color: page.dashboard.secondaryColor
                font.pixelSize: 12
                font.weight: 600
            }
        }
    }

    columns: 3
    rowSpacing: dashboard.spacing
    columnSpacing: dashboard.spacing

    Chip {
        Layout.fillWidth: true
        Layout.fillHeight: true
        glyph: "memory"
        title: "CPU"
        subtitle: (page.cpuSensor?.name || page.dashboard.cpuName).trim()
        value: page.cpu?.percent.total ?? 0
        temp: page.cpuSensor?.temp ?? 0
        details: `${((page.cpuSensor?.clock || page.cpu?.freq.current || 0) / 1000).toFixed(2)} GHz · ${page.cpu?.cores.physical ?? 0} cores / ${page.cpu?.cores.total ?? 0} threads`
        history: page.dashboard.cpuHistory
    }

    Chip {
        Layout.fillWidth: true
        Layout.fillHeight: true
        glyph: "developer_board"
        title: "GPU"
        subtitle: page.gpu?.name || page.gpuSensor?.name || ""
        value: page.gpu?.utilization ?? 0
        temp: page.gpuSensor?.temp || page.gpu?.temp || 0
        details: qsTr("%1 / %2 GB video memory").arg(page.dashboard.gigabytes(page.gpu?.mem_used ?? 0))
            .arg(page.dashboard.gigabytes(page.gpu?.mem_total ?? 0))
        history: page.dashboard.gpuHistory
    }

    Ring {
        Layout.rowSpan: 2
        Layout.fillHeight: true
        Layout.preferredWidth: 200
        glyph: "memory_alt"
        title: qsTr("Memory")
        value: page.memory?.virtual?.percent ?? 0
        amounts: `${page.dashboard.gigabytes(page.memory?.virtual?.used ?? 0)} / ${page.dashboard.gigabytes(page.memory?.virtual?.total ?? 0)} GB`
    }

    Ring {
        Layout.fillWidth: true
        Layout.fillHeight: true
        glyph: "hard_drive"
        title: qsTr("Storage")
        value: page.storageTotal > 0 ? 100 * page.storageUsed / page.storageTotal : 0
        amounts: page.storageTotal > 0
            ? `${Math.round(page.storageUsed / 1073741824)} / ${Math.round(page.storageTotal / 1073741824)} GB`
            : qsTr("Reading…")
    }

    // The network: its last minute of downloads, then the rates and this session's totals
    Card {
        Layout.fillWidth: true
        Layout.fillHeight: true
        implicitHeight: networkColumn.implicitHeight + 32

        ColumnLayout {
            id: networkColumn

            anchors.fill: parent
            anchors.margins: 16
            spacing: 8

            RowLayout {
                spacing: 8

                Icon {
                    text: "swap_vert"
                }
                Label {
                    text: qsTr("Network")
                    font.pixelSize: 15
                    font.weight: 700
                }
            }

            HistoryGraph {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 40
                visible: page.dashboard.downloadHistory.length > 1
                values: page.dashboard.downloadHistory
                maximum: Math.max(1024, ...page.dashboard.downloadHistory, ...page.dashboard.uploadHistory)
                lineColor: page.dashboard.accentColor
                grid: false
            }

            Repeater {
                model: [
                    { glyph: "download", name: qsTr("Download"), value: page.dashboard.speed(page.network?.downloadRate ?? 0) },
                    { glyph: "upload", name: qsTr("Upload"), value: page.dashboard.speed(page.network?.uploadRate ?? 0) },
                    { glyph: "sync_alt", name: qsTr("This session"), value: `↓ ${page.dashboard.speed(page.network?.sessionDownloaded ?? 0).replace("/s", "")}   ↑ ${page.dashboard.speed(page.network?.sessionUploaded ?? 0).replace("/s", "")}` }
                ]

                delegate: RowLayout {
                    id: flow

                    required property var modelData

                    Layout.fillWidth: true
                    spacing: 8

                    Icon {
                        text: flow.modelData.glyph
                        color: page.dashboard.tertiaryColor
                        font.pixelSize: 15
                    }
                    Label {
                        Layout.fillWidth: true
                        text: flow.modelData.name
                        color: page.dashboard.secondaryColor
                        font.pixelSize: 12
                    }
                    Label {
                        text: flow.modelData.value
                        font.pixelSize: 12
                        font.weight: 700
                    }
                }
            }
        }
    }
}
