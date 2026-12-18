pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../../layouts"
import "../FrameWelcome"

// Caelestia's session menu: big square buttons stacked in a panel that grows out of a side bar, opened with a hotkey.
// Click one, or move with the arrows and press Enter; Escape or the hotkey closes it. It takes no room on the bar.
Item {
    id: session

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // Alt+U belongs to whkd (Nitro Sense)
    // Set in the welcome guide's settings
    property string hotkey: ThemeSettings.sessionHotkey
    property int buttonSize: 72
    // Each button: its glyph, its name and the PowerSession action it runs
    property var buttons: [
        { glyph: "lock", name: qsTr("Lock"), action: "lock" },
        { glyph: "logout", name: qsTr("Sign out"), action: "signout" },
        { glyph: "downloading", name: qsTr("Hibernate"), action: "hibernate" },
        { glyph: "restart_alt", name: qsTr("Restart"), action: "restart" },
        { glyph: "power_settings_new", name: qsTr("Shut down"), action: "shutdown" }
    ]
    property color buttonColor: theme.colors.card
    property color selectedColor: theme.colors.accent
    property color textColor: theme.colors.text
    property color textOnAccentColor: theme.colors.textOnAccent
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    iconFont.pixelSize: 26

    property int current: buttons.length - 1

    implicitWidth: 0
    implicitHeight: 0

    Component.onDestruction: drawer.hide()

    function run(index: int) {
        drawer.close()
        power.run(buttons[index].action)
    }

    Hotkey {
        keys: session.hotkey
        onActivated: {
            session.current = session.buttons.length - 1
            drawer.toggle()
        }
    }

    PowerSession {
        id: power
    }

    FrameDrawer {
        id: drawer

        bar: session.bar
        title: "Frame Session"

        ColumnLayout {
            spacing: 12

            Keys.onUpPressed: session.current = Math.max(0, session.current - 1)
            Keys.onDownPressed: session.current = Math.min(session.buttons.length - 1, session.current + 1)
            Keys.onReturnPressed: session.run(session.current)
            Keys.onEnterPressed: session.run(session.current)

            Repeater {
                model: session.buttons

                delegate: Rectangle {
                    id: button

                    required property var modelData
                    required property int index
                    readonly property bool selected: index === session.current

                    implicitWidth: session.buttonSize
                    implicitHeight: session.buttonSize
                    radius: selected ? session.buttonSize / 2 : 18
                    color: selected ? session.selectedColor : session.buttonColor
                    Accessible.role: Accessible.Button
                    Accessible.name: modelData.name

                    Behavior on radius {
                        NumberAnimation { duration: 250; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                    }
                    Behavior on color {
                        ColorAnimation { duration: 150 }
                    }

                    Text {
                        anchors.centerIn: parent
                        text: button.modelData.glyph
                        color: button.selected ? session.textOnAccentColor : session.textColor
                        font.family: session.iconFont.family
                        font.pixelSize: session.iconFont.pixelSize
                    }

                    HoverHandler {
                        id: buttonHover

                        cursorShape: Qt.PointingHandCursor
                        onHoveredChanged: {
                            if (hovered)
                                session.current = button.index
                        }
                    }

                    TapHandler {
                        onTapped: session.run(button.index)
                    }

                    QQC.ToolTip {
                        parent: button
                        popupType: QQC.Popup.Window
                        visible: buttonHover.hovered
                        delay: 600
                        text: button.modelData.name
                    }
                }
            }
        }
    }
}
