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

// Media: the cover, the track, a bar to seek and the controls
RowLayout {
    id: page

    // FrameDashboard, which holds the settings and services this page reads
    required property var dashboard
    readonly property var player: dashboard.services.player
    readonly property var panel: dashboard.services.panel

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

    component Control: Text {
        id: control

        signal clicked

        color: enabled ? page.dashboard.textColor : page.dashboard.tertiaryColor
        font.family: page.dashboard.iconFont.family
        font.pixelSize: 18
        padding: 4

        HoverHandler {
            cursorShape: Qt.PointingHandCursor
        }

        TapHandler {
            onTapped: control.clicked()
        }
    }

    spacing: 24

    // A round cover with the music's bands rising around it
    ColumnLayout {
        Layout.alignment: Qt.AlignVCenter
        spacing: 4

        // A round cover with the music's bands rising around it
        Item {
            id: coverArea

            readonly property real coverSize: 176
            readonly property real reach: 36
            readonly property int bands: 64

            implicitWidth: coverSize + 2 * (reach + 6)
            implicitHeight: implicitWidth

            AudioLevels {
                id: visualizer

                bands: coverArea.bands
                running: panel.visible && dashboard.currentTab === 1
            }

            Repeater {
                model: coverArea.bands

                delegate: Rectangle {
                    id: band

                    required property int index
                    readonly property real center: coverArea.width / 2

                    width: 4
                    height: 4 + (visualizer.levels[index] ?? 0) * coverArea.reach
                    radius: 2
                    color: dashboard.accentColor
                    opacity: 0.75
                    x: center - width / 2
                    y: center - coverArea.coverSize / 2 - 6 - height
                    transform: Rotation {
                        origin.x: band.width / 2
                        origin.y: band.center - band.y
                        angle: band.index * 360 / coverArea.bands
                    }
                }
            }

            Item {
                anchors.centerIn: parent
                width: coverArea.coverSize
                height: coverArea.coverSize

            Rectangle {
                anchors.fill: parent
                radius: width / 2
                color: dashboard.cardColor
                visible: bigCover.status !== Image.Ready

                Label {
                    anchors.centerIn: parent
                    text: "music_note"
                    color: dashboard.tertiaryColor
                    font.family: dashboard.iconFont.family
                    font.pixelSize: 56
                }
            }

            Image {
                id: bigCover

                anchors.fill: parent
                visible: false
                source: dashboard.coverBlank ? "" : player.thumbnail
                cache: false
                onStatusChanged: dashboard.coverFailed(status)
                sourceSize: Qt.size(440, 440)
                fillMode: Image.PreserveAspectCrop
            }

            Rectangle {
                id: bigCoverMask

                anchors.fill: parent
                radius: width / 2
                visible: false
                layer.enabled: true
            }

            MultiEffect {
                anchors.fill: parent
                source: bigCover
                visible: bigCover.status === Image.Ready
                maskEnabled: true
                maskSource: bigCoverMask
            }
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.preferredWidth: 300
        Layout.fillHeight: true
        Layout.rightMargin: 8
        spacing: 4

        Item {
            Layout.fillHeight: true
        }

        // Where the sound comes from, and the pin that keeps the small player under the top bar
        RowLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 10
            visible: player.available
            spacing: 8

            Rectangle {
                implicitWidth: sourceRow.implicitWidth + 20
                implicitHeight: 28
                radius: height / 2
                color: dashboard.cardColor

                Row {
                    id: sourceRow

                    anchors.centerIn: parent
                    spacing: 6

                    Image {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: dashboard.sourceIcon !== ""
                        width: 16
                        height: 16
                        sourceSize: Qt.size(32, 32)
                        source: dashboard.sourceIcon
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: dashboard.sourceIcon === ""
                        text: "music_note"
                        color: dashboard.secondaryColor
                        font.family: dashboard.iconFont.family
                        font.pixelSize: 16
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: player.appName || player.process.replace(/\.exe$/i, "")
                        color: dashboard.secondaryColor
                        font.pixelSize: 12
                    }
                }
            }

            Item {
                Layout.fillWidth: true
            }

            Rectangle {
                implicitWidth: pinRow.implicitWidth + 20
                implicitHeight: 28
                radius: height / 2
                color: dashboard.mediaPinned ? dashboard.accentColor
                    : pinHover.hovered ? dashboard.trackColor : dashboard.cardColor

                Row {
                    id: pinRow

                    anchors.centerIn: parent
                    spacing: 4

                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "push_pin"
                        color: dashboard.mediaPinned ? dashboard.textOnAccentColor : dashboard.secondaryColor
                        font.family: dashboard.iconFont.family
                        font.pixelSize: 15
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: dashboard.mediaPinned ? qsTr("Pinned") : qsTr("Pin")
                        color: dashboard.mediaPinned ? dashboard.textOnAccentColor : dashboard.secondaryColor
                        font.pixelSize: 12
                        font.weight: 600
                    }
                }

                HoverHandler {
                    id: pinHover
                    cursorShape: Qt.PointingHandCursor
                }
                TapHandler {
                    onTapped: dashboard.togglePin()
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: player.available ? player.title : qsTr("Nothing playing")
            color: dashboard.textColor
            font.family: dashboard.font.family
            font.pixelSize: 24
            font.weight: 700
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }

        Label {
            Layout.fillWidth: true
            Layout.topMargin: 2
            visible: player.available
            text: player.artist
            color: dashboard.accentColor
            font.pixelSize: 14
            font.weight: 600
        }

        Label {
            Layout.fillWidth: true
            visible: player.available && player.albumTitle !== ""
            text: player.albumTitle
            color: dashboard.secondaryColor
            font.pixelSize: 12
        }

        // Shows where a drag would seek to until the button is released
        Item {
            id: seekBar

            readonly property real fraction: seekArea.pressed ? seekArea.fraction
                : player.duration > 0 ? Math.min(1, player.position / player.duration) : 0

            Layout.fillWidth: true
            Layout.topMargin: 16
            implicitHeight: 16
            enabled: player.available && player.canSeek && player.duration > 0

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: 4
                radius: 2
                color: dashboard.trackColor

                Rectangle {
                    width: parent.width * seekBar.fraction
                    height: parent.height
                    radius: 2
                    color: dashboard.accentColor
                }
            }

            Rectangle {
                visible: seekBar.enabled
                anchors.verticalCenter: parent.verticalCenter
                x: (parent.width - width) * seekBar.fraction
                width: 12
                height: 12
                radius: 6
                color: dashboard.accentColor
            }

            MouseArea {
                id: seekArea

                property real fraction: 0

                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onPressed: mouse => fraction = Math.max(0, Math.min(1, mouse.x / width))
                onPositionChanged: mouse => fraction = Math.max(0, Math.min(1, mouse.x / width))
                onReleased: player.seek(fraction * player.duration)
            }
        }

        RowLayout {
            Layout.fillWidth: true

            Label {
                text: dashboard.timeText(seekBar.fraction * player.duration)
                color: dashboard.tertiaryColor
                font.pixelSize: 11
            }

            Item {
                Layout.fillWidth: true
            }

            Label {
                text: dashboard.timeText(player.duration)
                color: dashboard.tertiaryColor
                font.pixelSize: 11
            }
        }

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: 6
            spacing: 18
            enabled: player.available

            Control {
                text: "shuffle"
                enabled: player.canShuffle
                color: player.shuffle ? dashboard.accentColor : enabled ? dashboard.secondaryColor
                    : dashboard.tertiaryColor
                font.pixelSize: 15
                onClicked: player.toggleShuffle()
            }

            Control {
                text: "skip_previous"
                enabled: player.canPrevious
                onClicked: player.previous()
            }

            Rectangle {
                implicitWidth: 48
                implicitHeight: 48
                radius: 24
                color: dashboard.accentColor
                opacity: player.canPlayPause ? 1 : 0.5

                Control {
                    anchors.centerIn: parent
                    text: player.playing ? "pause" : "play_arrow"
                    enabled: player.canPlayPause
                    color: dashboard.textOnAccentColor
                    font.pixelSize: 20
                    onClicked: player.playPause()
                }
            }

            Control {
                text: "skip_next"
                enabled: player.canNext
                onClicked: player.next()
            }

            Control {
                text: player.repeat === "track" ? "repeat_one" : "repeat"
                enabled: player.canRepeat
                color: player.repeat !== "none" ? dashboard.accentColor : enabled
                    ? dashboard.secondaryColor : dashboard.tertiaryColor
                font.pixelSize: 15
                onClicked: player.cycleRepeat()
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }

    // The lyrics, from lrclib.net. Synced ones scroll to the line being sung, which grows, glows with
    // the music's bass and fills letter by letter; the others shrink, fade and blur with distance.
    // Click a synced line to jump to it
    Card {
        id: lyricsCard

        // The bass, 0 to 1, from the cover's visualizer
        readonly property real beat: {
            const levels = visualizer.levels
            const count = Math.min(6, levels.length)
            let sum = 0
            for (let i = 0; i < count; i++)
                sum += levels[i]
            return count > 0 ? sum / count : 0
        }

        function scrollToCurrent() {
            const item = lyricRepeater.itemAt(dashboard.lyricIndex)
            scroll.to = item ? Math.max(-lyricFlick.topMargin, Math.min(
                lyricFlick.contentHeight - lyricFlick.height + lyricFlick.bottomMargin,
                item.y + item.height / 2 - lyricFlick.height / 2)) : -lyricFlick.topMargin
            scroll.restart()
        }

        Layout.fillHeight: true
        implicitWidth: 300
        implicitHeight: 300
        clip: true

        Connections {
            target: dashboard

            function onLyricIndexChanged() {
                lyricsCard.scrollToCurrent()
            }

            function onLyricsChanged() {
                scroll.stop()
                lyricFlick.contentY = -lyricFlick.topMargin
            }
        }

        Flickable {
            id: lyricFlick

            anchors.fill: parent
            anchors.margins: 12
            contentWidth: width
            contentHeight: lyricColumn.height
            // Room above the first line and below the last, so either can sit in the middle
            topMargin: height / 2
            bottomMargin: height / 2
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            NumberAnimation {
                id: scroll

                target: lyricFlick
                property: "contentY"
                duration: 650
                easing.type: Easing.BezierSpline
                easing.bezierCurve: dashboard.spatialCurve
            }

            Column {
                id: lyricColumn

                width: lyricFlick.width
                spacing: 14

                Repeater {
                    id: lyricRepeater

                    model: dashboard.lyrics

                    delegate: Text {
                        id: line

                        required property var modelData
                        required property int index
                        readonly property bool synced: modelData.time >= 0
                        readonly property bool current: index === dashboard.lyricIndex
                        readonly property int distance: synced && dashboard.lyricIndex >= 0
                            ? Math.abs(index - dashboard.lyricIndex) : 0

                        // Narrower than the column, so the grown current line still fits
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: lyricColumn.width / 1.15
                        text: current ? dashboard.karaoke(modelData.text || "♪",
                                dashboard.sungChars(index, dashboard.lyricTime), dashboard.accentColor,
                                Qt.alpha(dashboard.textColor, 0.3))
                            : dashboard.escapeHtml(modelData.text || "♪")
                        textFormat: Text.RichText
                        wrapMode: Text.Wrap
                        horizontalAlignment: Text.AlignHCenter
                        color: synced && index < dashboard.lyricIndex ? dashboard.tertiaryColor
                            : dashboard.secondaryColor
                        font.family: dashboard.font.family
                        font.pixelSize: 16
                        font.weight: current ? 700 : 500
                        transformOrigin: Item.Center
                        // The current line stands out: bigger and fully lit; the others step back
                        scale: current ? 1.15 : distance === 0 ? 1 : 0.9
                        opacity: current || distance === 0 ? 1 : Math.max(0.15, 0.6 - (distance - 1) * 0.15)

                        Behavior on scale {
                            NumberAnimation {
                                duration: 500
                                easing.type: Easing.BezierSpline
                                easing.bezierCurve: dashboard.spatialCurve
                            }
                        }
                        Behavior on opacity {
                            NumberAnimation { duration: 400; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                        }

                        // Blur for the lines around, a glow for the current one; far lines are faint
                        // enough without either
                        layer.enabled: synced && distance <= 3
                        layer.effect: MultiEffect {
                            blurEnabled: !line.current
                            blur: Math.min(1, line.distance * 0.3)
                            blurMax: 12
                            shadowEnabled: line.current
                            shadowColor: dashboard.accentColor
                            shadowHorizontalOffset: 0
                            shadowVerticalOffset: 0
                            shadowBlur: 0.6
                            shadowOpacity: 0.2 + 0.5 * lyricsCard.beat
                        }

                        TapHandler {
                            enabled: line.synced && player.canSeek
                            onTapped: player.seek(line.modelData.time)
                        }
                    }
                }
            }
        }

        Label {
            anchors.centerIn: parent
            visible: dashboard.lyrics.length === 0
            text: dashboard.lyricsState === "loading" ? qsTr("Looking for lyrics…")
                : player.available ? qsTr("No lyrics found") : qsTr("Nothing playing")
            color: dashboard.tertiaryColor
        }
    }
}
