pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../../layouts"

// Volume and brightness as tall sliders in a panel that grows out of a side bar, like Caelestia's OSD. It shows
// while the volume changes and while the pointer rests on the middle of the bar. Drag or scroll a slider to set it,
// click the volume icon to mute. Brightness hides on screens Windows can't dim.
Item {
    id: osd

    required property BarBase bar
    readonly property Theme theme: bar.theme
    // On every screen's bar; a volume change pops it out on the main screen only (hovering works on each)
    readonly property bool primary: Qt.application.screens.length > 0 && Qt.application.screens[0].name === bar.screenName

    // Length of the stretch in the middle of the bar that shows the sliders, in pixels
    property int hoverLength: 200
    // How long the sliders stay after the volume changes, in milliseconds; leaving them closes them as quickly as
    // the other panels
    property int flashDuration: 1500
    property int sliderWidth: 40
    property int sliderLength: 180
    property color trackColor: theme.colors.card
    property color fillColor: theme.colors.accent
    property color iconColor: theme.colors.textOnAccent
    property color mutedColor: theme.colors.textTertiary
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    iconFont.pixelSize: 16

    // The bar hides widgets with no size, so the OSD takes the hover stretch; nothing is drawn there
    implicitWidth: bar.width
    implicitHeight: hoverLength

    Component.onDestruction: drawer.hide()

    HoverHandler {
        id: zoneHover

        onHoveredChanged: {
            if (hovered)
                drawer.open(false)
        }
    }

    AudioOutput {
        id: audio
    }

    DisplayBrightness {
        id: brightness

        window: osd.Window.window
        // External monitors only at start: reading them every minute costs more than their own buttons' changes are worth
        pollInterval: 0
    }

    // Changes made from the OSD itself don't need to reopen it
    Connections {
        target: audio

        function onVolumeChanged() {
            osd.flash()
        }

        function onMutedChanged() {
            osd.flash()
        }
    }

    // The first readings after loading aren't changes
    property bool settled: false

    Timer {
        interval: 2000
        running: true
        onTriggered: osd.settled = true
    }

    function flash() {
        if (!settled || !primary)
            return
        drawer.open(false)
        flashTimer.restart()
    }

    Timer {
        id: flashTimer

        interval: osd.flashDuration
        onTriggered: drawer.release()
    }

    // A tall rounded track filled from the bottom, its icon in the fill
    component Slider: Rectangle {
        id: slider

        // 0 to 100
        required property int value
        required property string glyph
        property bool dimmed: false

        signal moved(int value)
        signal iconClicked

        implicitWidth: osd.sliderWidth
        implicitHeight: osd.sliderLength
        radius: width / 2
        color: osd.trackColor

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: Math.max(width, parent.height * slider.value / 100)
            radius: width / 2
            color: slider.dimmed ? osd.mutedColor : osd.fillColor

            Behavior on height {
                enabled: !drag.pressed
                NumberAnimation { duration: 150; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
            }
        }

        MouseArea {
            id: drag

            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor

            function set(y: real) {
                slider.moved(Math.round(Math.max(0, Math.min(1, 1 - y / height)) * 100))
            }

            onPressed: mouse => set(mouse.y)
            onPositionChanged: mouse => set(mouse.y)
            onWheel: wheel => slider.moved(Math.max(0, Math.min(100, slider.value + (wheel.angleDelta.y > 0 ? 2 : -2))))
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: (slider.width - height) / 2
            text: slider.glyph
            color: osd.iconColor
            font.family: osd.iconFont.family
            font.pixelSize: osd.iconFont.pixelSize

            TapHandler {
                onTapped: slider.iconClicked()
            }
        }
    }

    FrameDrawer {
        id: drawer

        bar: osd.bar
        keepOpen: zoneHover.hovered
        title: "Frame OSD"

        RowLayout {
            spacing: 12

            Slider {
                value: audio.volume
                glyph: audio.muted ? "volume_off" : "volume_up"
                dimmed: audio.muted
                visible: audio.available
                onMoved: value => audio.setVolume(value)
                onIconClicked: audio.toggleMute()
            }

            Slider {
                value: Math.max(0, brightness.brightness)
                glyph: "brightness_6"
                visible: brightness.available
                onMoved: value => brightness.setBrightness(value)
            }
        }
    }
}
