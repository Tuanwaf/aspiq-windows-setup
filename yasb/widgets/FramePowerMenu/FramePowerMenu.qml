pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import QtQuick.Templates as T
import Yasb.Common
import Yasb
import Yasb.Bar
import Yasb.Themes

// The power menu with its buttons as planets: your picture and name are the sun, and each button orbits it on its
// own ellipse, slower the farther out it is. The planets fly out of the sun as the menu fades in, and the orbits
// slow to a stop while the pointer or the keyboard focus is on a button, so it is easy to hit.
Item {
    id: powerMenu

    component PopupIcons: QtObject {
        property string user
        property string lock
        property string signout
        property string sleep
        property string hibernate
        property string restart
        property string shutdown
        property string forceRestart
        property string forceShutdown
    }

    component Settings: QtObject {
        required property Theme theme

        // The glyph on the bar, drawn in iconFont and the text colour
        property string icon: "power_settings_new"
        property int iconSize: theme.bar.iconFont.pixelSize
        // The buttons, in order, each with its action's icon from popupIcons. Actions: lock, signout, sleep, hibernate,
        // restart, shutdown, force_restart, force_shutdown. The first is the closest to the sun
        property var buttons: [
            { action: "lock", label: qsTr("Lock") },
            { action: "signout", label: qsTr("Sign out") },
            { action: "sleep", label: qsTr("Sleep") },
            { action: "restart", label: qsTr("Restart") },
            { action: "shutdown", label: qsTr("Shut down") }
        ]
        // Your picture, name, email and account type above the buttons
        property bool showUser: true
        property int avatarSize: 96
        property bool showUptime: false
        // Seconds the innermost planet takes for one orbit; the others take longer the farther out they are
        property real orbitPeriod: 30
        // A faint line along each orbit
        property bool orbitRings: true
        // Planets on the near side of their orbit are a little bigger and brighter than on the far side
        property bool orbitDepth: true
        // How dark the screen gets behind the menu, 0 to 1; it is also blurred when the bar has a backdrop
        property real dim: 0.60
        // Fade in and out, in milliseconds
        property int animationDuration: 200
        // The icon on the bar takes the theme's text colour unless the widget file sets it
        property color textColor: theme.colors.text
        // Text and icons on the full-screen menu, which is always over a darkened screen
        property color menuColor: "#ffffff"
        // Glyphs take the theme's icon font, each part unless the widget file sets it
        property font iconFont
        iconFont.family: theme.bar.iconFont.family
        iconFont.weight: theme.bar.iconFont.weight
        iconFont.variableAxes: theme.bar.iconFont.variableAxes
        // The popup: the theme's, unless set here
        // The user's name, email and account type, each button's glyph and text, and the uptime, in the theme's
        // popup font family
        property font userNameFont
        userNameFont.family: theme.popup.font.family
        userNameFont.pixelSize: 32
        userNameFont.weight: 600
        property font emailFont
        emailFont.family: theme.popup.font.family
        emailFont.pixelSize: 13
        emailFont.weight: 600
        property font accountTypeFont
        accountTypeFont.family: theme.popup.font.family
        accountTypeFont.pixelSize: 11
        accountTypeFont.weight: 600
        property int buttonIconSize: 24
        property font buttonFont
        buttonFont.family: theme.popup.font.family
        buttonFont.pixelSize: 13
        buttonFont.weight: 600
        property font uptimeFont
        uptimeFont.family: theme.popup.font.family
        uptimeFont.pixelSize: 12
        readonly property PopupIcons popupIcons: PopupIcons {
            // In place of your picture while there is none
            user: "person"
            lock: "lock"
            signout: "logout"
            sleep: "bedtime"
            restart: "restart_alt"
            shutdown: "power_settings_new"
        }
        property font popupIconFont
        popupIconFont.family: theme.popup.iconFont.family
        popupIconFont.weight: theme.popup.iconFont.weight
        popupIconFont.variableAxes: theme.popup.iconFont.variableAxes
    }

    required property BarBase bar
    readonly property Theme theme: bar.theme
    readonly property Settings settings: Settings {
        theme: powerMenu.theme
    }

    readonly property bool dark: theme.dark

    // Held so the garbage collector doesn't destroy the open menu
    property Window opened: null

    implicitWidth: settings.iconSize
    implicitHeight: settings.iconSize
    Accessible.role: Accessible.Button
    Accessible.name: qsTr("Power menu")
    Accessible.onPressAction: open()

    function open() {
        if (opened)
            return
        const screen = powerMenu.Screen
        opened = overlay.createObject(null, {
            area: Qt.rect(screen.virtualX, screen.virtualY, screen.width, screen.height)
        })
    }

    // force_restart reads popupIcons.forceRestart
    function buttonIcon(action: string): string {
        return settings.popupIcons[action.replace(/_(\w)/g, (match, letter) => letter.toUpperCase())] ?? ""
    }

    function uptimeText(seconds: int): string {
        const days = Math.floor(seconds / 86400)
        const hours = Math.floor(seconds % 86400 / 3600)
        const minutes = Math.floor(seconds % 3600 / 60)
        if (days > 0)
            return qsTr("Up %1 d %2 h").arg(days).arg(hours)
        if (hours > 0)
            return qsTr("Up %1 h %2 min").arg(hours).arg(minutes)
        return qsTr("Up %1 min").arg(minutes)
    }

    PowerSession {
        id: power
    }

    Text {
        anchors.centerIn: parent
        text: powerMenu.settings.icon
        color: powerMenu.settings.textColor
        font.family: powerMenu.settings.iconFont.family
        font.weight: powerMenu.settings.iconFont.weight
        font.variableAxes: powerMenu.settings.iconFont.variableAxes
        font.pixelSize: powerMenu.settings.iconSize
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: powerMenu.open()
    }

    Component {
        id: overlay

        PopupWindow {
            id: window

            required property rect area
            property real reveal: 0
            // The action to run once the menu has faded out, "" to only close
            property string pending: ""

            // Seconds of orbiting so far. Time stands still while a button is hovered or focused, and eases back
            property real orbitTime: 0
            // How many buttons are hovered or keyboard-focused
            property int holds: 0
            property real timeScale: holds > 0 ? 0 : 1

            readonly property bool withUser: powerMenu.settings.showUser
            readonly property int count: powerMenu.settings.buttons.length
            // The sun's block is wide and short, so the orbits are ellipses that clear it
            readonly property real fit: count > 0 ? Math.min(1,
                width * 0.92 / (2 * (orbitX(count - 1) + 60)),
                height * 0.92 / (2 * (orbitY(count - 1) + 80))) : 1

            // Half the width and height of the orbit of button i
            function orbitX(i: int): real {
                return (withUser ? 300 : 150) + i * (withUser ? 105 : 95)
            }

            function orbitY(i: int): real {
                return (withUser ? 175 : 95) + i * (withUser ? 62 : 58)
            }

            function dismiss(action: string) {
                if (fadeOut.running)
                    return
                pending = action
                fadeIn.stop()
                fadeOut.start()
            }

            flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
            color: "transparent"
            x: area.x
            y: area.y
            width: area.width
            height: area.height

            Behavior on timeScale {
                NumberAnimation {
                    duration: 250
                    easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
                }
            }

            Component.onCompleted: {
                power.refresh()
                visible = true
                requestActivate()
                fadeIn.start()
            }

            onActiveChanged: {
                if (!active)
                    dismiss("")
            }

            onVisibleChanged: {
                if (visible)
                    return
                // Cleared now, the window itself is deleted later, so the menu can open again straight away
                powerMenu.opened = null
                destroy()
            }

            FrameAnimation {
                running: window.visible
                onTriggered: window.orbitTime += frameTime * window.timeScale
            }

            NumberAnimation {
                id: fadeIn

                target: window
                property: "reveal"
                to: 1
                duration: powerMenu.settings.animationDuration
                easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
            }

            SequentialAnimation {
                id: fadeOut

                NumberAnimation {
                    target: window
                    property: "reveal"
                    to: 0
                    duration: powerMenu.settings.animationDuration
                    easing.type: Easing.BezierSpline; easing.bezierCurve: [0.3, 0, 0.8, 0.15, 1, 1]
                }

                ScriptAction {
                    script: {
                        const action = window.pending
                        window.close()
                        if (action)
                            power.run(action)
                    }
                }
            }

            // Blurred behind when the bar has a backdrop, like the bar's popups, and fading with the menu
            Backdrop {
                bar: powerMenu.Window.window
                item: shade
            }

            Rectangle {
                id: shade

                anchors.fill: parent
                color: Qt.alpha("#000000", powerMenu.settings.dim)
                opacity: window.reveal
            }

            // A click anywhere but a button closes the menu
            MouseArea {
                anchors.fill: parent
                onClicked: window.dismiss("")
            }

            FocusScope {
                anchors.fill: parent
                focus: true
                Keys.onEscapePressed: window.dismiss("")

                // The solar system: its origin is the sun, at the middle of the screen
                Item {
                    id: system

                    anchors.centerIn: parent
                    width: 1
                    height: 1
                    opacity: window.reveal
                    scale: window.fit * (0.86 + 0.14 * window.reveal)

                    // The orbits, growing out of the sun with the planets
                    Repeater {
                        model: powerMenu.settings.orbitRings ? window.count : 0

                        Shape {
                            id: ring

                            required property int index

                            preferredRendererType: Shape.CurveRenderer

                            ShapePath {
                                fillColor: "transparent"
                                strokeColor: Qt.alpha(powerMenu.settings.menuColor, 0.08)
                                strokeWidth: 1

                                PathAngleArc {
                                    centerX: 0
                                    centerY: 0
                                    radiusX: Math.max(0.1, window.reveal * window.orbitX(ring.index))
                                    radiusY: Math.max(0.1, window.reveal * window.orbitY(ring.index))
                                    startAngle: 0
                                    sweepAngle: 360
                                }
                            }
                        }
                    }

                    // The sun
                    Column {
                        anchors.centerIn: parent
                        visible: powerMenu.settings.showUser
                        spacing: 6

                        Item {
                            id: avatar

                            anchors.horizontalCenter: parent.horizontalCenter
                            width: powerMenu.settings.avatarSize
                            height: powerMenu.settings.avatarSize

                            Rectangle {
                                anchors.fill: parent
                                radius: width / 2
                                color: Qt.alpha(powerMenu.settings.menuColor, 0.1)
                                border.color: Qt.alpha(powerMenu.settings.menuColor, 0.2)
                                visible: picture.status !== Image.Ready

                                Text {
                                    anchors.centerIn: parent
                                    text: powerMenu.settings.popupIcons.user
                                    color: powerMenu.settings.menuColor
                                    font.family: powerMenu.settings.popupIconFont.family
                                    font.weight: powerMenu.settings.popupIconFont.weight
                                    font.variableAxes: powerMenu.settings.popupIconFont.variableAxes
                                    font.pixelSize: Math.round(powerMenu.settings.avatarSize * 0.4)
                                }
                            }

                            Item {
                                anchors.fill: parent
                                visible: picture.status === Image.Ready
                                layer.enabled: visible
                                layer.effect: MultiEffect {
                                    maskEnabled: true
                                    maskSource: circle
                                    maskThresholdMin: 0.5
                                    maskSpreadAtMin: 1
                                }

                                Image {
                                    id: picture

                                    anchors.fill: parent
                                    source: power.avatar
                                    sourceSize: Qt.size(powerMenu.settings.avatarSize * 2, powerMenu.settings.avatarSize * 2)
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                }

                                Rectangle {
                                    id: circle

                                    anchors.fill: parent
                                    radius: width / 2
                                    visible: false
                                    layer.enabled: true
                                }
                            }
                        }

                        Item {
                            width: 1
                            height: 8
                        }

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            text: power.userName
                            color: powerMenu.settings.menuColor
                            font: powerMenu.settings.userNameFont
                        }

                        Text {
                            anchors.horizontalCenter: parent.horizontalCenter
                            // Hidden: the email stays off screen
                            visible: false
                            text: power.email
                            color: Qt.alpha(powerMenu.settings.menuColor, 0.7)
                            font: powerMenu.settings.emailFont
                        }

                        Rectangle {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: accountLabel.implicitWidth + 16
                            height: accountLabel.implicitHeight + 6
                            radius: height / 2
                            color: Qt.alpha(powerMenu.settings.menuColor, 0.12)

                            Text {
                                id: accountLabel

                                anchors.centerIn: parent
                                text: power.accountType
                                color: Qt.alpha(powerMenu.settings.menuColor, 0.85)
                                font: powerMenu.settings.accountTypeFont
                            }
                        }
                    }

                    // The planets
                    Repeater {
                        model: powerMenu.settings.buttons

                        T.AbstractButton {
                            id: button

                            required property var modelData
                            required property int index

                            // Where it is on its ellipse. Farther out takes longer, as with Kepler's third law, and
                            // each starts at a different angle
                            readonly property real angle: index * 2.399
                                + window.orbitTime * 2 * Math.PI / (powerMenu.settings.orbitPeriod * Math.pow(1 + index * 0.35, 1.5))
                            // 1 on the near side of the orbit (the bottom), -1 on the far side
                            readonly property real depth: Math.sin(angle)
                            readonly property real nearness: powerMenu.settings.orbitDepth ? (depth + 1) / 2 : 1

                            objectName: `power-${modelData.action}`
                            width: 88
                            height: 100
                            // The disc's middle is on the orbit
                            x: -width / 2 + window.reveal * window.orbitX(index) * Math.cos(angle)
                            y: -44 + window.reveal * window.orbitY(index) * depth
                            z: depth
                            scale: powerMenu.settings.orbitDepth ? 0.85 + 0.2 * nearness : 1
                            opacity: powerMenu.settings.orbitDepth ? 0.8 + 0.2 * nearness : 1
                            focus: index === 0
                            text: modelData.label ?? modelData.action
                            Accessible.name: text
                            onClicked: window.dismiss(modelData.action)
                            onHoveredChanged: window.holds += hovered ? 1 : -1
                            onVisualFocusChanged: window.holds += visualFocus ? 1 : -1
                            Keys.onReturnPressed: clicked()
                            Keys.onEnterPressed: clicked()
                            Keys.onRightPressed: nextItemInFocusChain(true)?.forceActiveFocus(Qt.TabFocusReason)
                            Keys.onLeftPressed: nextItemInFocusChain(false)?.forceActiveFocus(Qt.BacktabFocusReason)

                            contentItem: Item {
                                Rectangle {
                                    id: disc

                                    anchors.horizontalCenter: parent.horizontalCenter
                                    width: 88
                                    height: 88
                                    radius: 44
                                    color: Qt.alpha(powerMenu.settings.theme.colors.accent, button.pressed ? 0.90
                                        : button.hovered || button.visualFocus ? 0.70 : 0.50)
                                    border.width: button.visualFocus ? 2 : 1
                                    border.color: Qt.alpha(powerMenu.settings.menuColor, button.visualFocus ? 0.28 : 0.014)

                                    Text {
                                        anchors.centerIn: parent
                                        text: powerMenu.buttonIcon(button.modelData.action)
                                        color: powerMenu.settings.menuColor
                                        font.family: powerMenu.settings.popupIconFont.family
                                        font.weight: powerMenu.settings.popupIconFont.weight
                                        font.variableAxes: powerMenu.settings.popupIconFont.variableAxes
                                        font.pixelSize: powerMenu.settings.buttonIconSize
                                    }
                                }

                                Text {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.top: disc.bottom
                                    anchors.topMargin: 10
                                    text: button.text
                                    color: powerMenu.settings.menuColor
                                    font: powerMenu.settings.buttonFont
                                }
                            }
                        }
                    }
                }

                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 48
                    visible: powerMenu.settings.showUptime
                    opacity: window.reveal
                    text: powerMenu.uptimeText(power.uptime)
                    color: Qt.alpha(powerMenu.settings.menuColor, 0.7)
                    font: powerMenu.settings.uptimeFont
                }
            }
        }
    }
}
