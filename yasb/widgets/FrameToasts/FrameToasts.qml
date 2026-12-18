pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"
import "../../layouts"

// Caelestia's notification popups: each new notification slides out of the upper end of a side bar as a card and
// leaves after a while; resting the pointer on one keeps it. A new one from an app already showing takes its card and
// counts them. Click a card to open it, the cross or a middle click to put it away (it stays in Windows' notification
// center).
// Windows would show its own banners as well, so with suppressNative it turns Windows' Do not disturb to
// "priority", which keeps notifications coming into the center without banners. "Alarms only" silences these
// popups too, and is what FrameUtilities' Do not disturb toggle switches to.
Item {
    id: toasts

    required property BarBase bar
    readonly property Theme theme: bar.theme
    // On every screen's bar, but only the main screen's shows the cards
    readonly property bool primary: Qt.application.screens.length > 0 && Qt.application.screens[0].name === bar.screenName

    // How long a card stays, in milliseconds; 0 shows no cards, and Windows shows its own banners again
    property int timeout: ThemeSettings.toastTimeout
    property int maxShown: 4
    property int cardWidth: 340
    property bool suppressNative: true
    property color cardColor: theme.colors.card
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property font font
    font.family: theme.popup.font.family
    font.pixelSize: 12
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    iconFont.pixelSize: 14

    // Notifications already known, by id; the ones there at start are known without being shown
    property var seen: ({})
    property bool primed: false
    readonly property bool quiet: dnd.status === "alarms"

    implicitWidth: 0
    implicitHeight: 0

    Component.onDestruction: drawer.hide()
    onTimeoutChanged: hideNativeBanners()

    function collect() {
        const fresh = []
        for (const notification of center.notifications) {
            if (seen[notification.id])
                continue
            seen[notification.id] = true
            if (primed && !quiet && timeout > 0)
                fresh.push(notification)
        }
        // Newest first in the list, so the oldest new one goes in first and ends up lowest
        for (const notification of fresh.reverse()) {
            const app = `${notification.appId}|${notification.appName}`
            let count = 1
            for (let i = 0; i < shown.count; i++) {
                if (shown.get(i).app === app) {
                    count += shown.get(i).count
                    shown.remove(i)
                    break
                }
            }
            shown.insert(0, {
                nid: notification.id,
                app,
                count,
                appName: notification.appName || qsTr("Notification"),
                title: notification.title,
                body: notification.body,
                icon: notification.icon,
                logo: notification.logo
            })
        }
        while (shown.count > maxShown)
            shown.remove(shown.count - 1)
        if (fresh.length > 0)
            drawer.open(false)
    }

    function remove(nid: int) {
        for (let i = 0; i < shown.count; i++) {
            if (shown.get(i).nid === nid) {
                shown.remove(i)
                return
            }
        }
    }

    function hideNativeBanners() {
        if (!primary || !suppressNative || !dnd.available)
            return
        if (timeout > 0 && dnd.status === "disabled")
            dnd.setStatus("priority")
        else if (timeout === 0 && dnd.status === "priority")
            dnd.setStatus("disabled")
    }

    NotificationCenter {
        id: center
    }

    Connections {
        target: center
        enabled: toasts.primary

        function onNotificationsChanged() {
            toasts.collect()
        }
    }

    DoNotDisturb {
        id: dnd

        onAvailableChanged: toasts.hideNativeBanners()
        onStatusChanged: toasts.hideNativeBanners()
    }

    // Notifications listed in the first moments were there before; later ones are new
    Timer {
        interval: 3000
        running: true
        onTriggered: {
            toasts.collect()
            toasts.primed = true
            toasts.hideNativeBanners()
        }
    }

    ListModel {
        id: shown
    }

    component Label: Text {
        color: toasts.textColor
        font.family: toasts.font.family
        font.pixelSize: toasts.font.pixelSize
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    FrameDrawer {
        id: drawer

        bar: toasts.bar
        align: "start"
        keepOpen: shown.count > 0
        barHoldsOpen: false
        closeDelay: 200
        title: "Frame Toasts"

        ColumnLayout {
            spacing: 8

            Repeater {
                model: shown

                delegate: Rectangle {
                    id: card

                    required property int nid
                    required property int count
                    required property string appName
                    required property string title
                    required property string body
                    required property string icon
                    required property string logo

                    implicitWidth: toasts.cardWidth
                    implicitHeight: cardRow.implicitHeight + 24
                    radius: 18
                    color: cardHover.hovered ? Qt.lighter(toasts.cardColor, 1.15) : toasts.cardColor

                    RowLayout {
                        id: cardRow

                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 12

                        Image {
                            Layout.preferredWidth: 40
                            Layout.preferredHeight: 40
                            Layout.alignment: Qt.AlignTop
                            visible: card.logo !== ""
                            source: card.logo
                            sourceSize: Qt.size(80, 80)
                            fillMode: Image.PreserveAspectCrop
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6

                                Image {
                                    Layout.preferredWidth: 14
                                    Layout.preferredHeight: 14
                                    visible: card.icon !== ""
                                    source: card.icon
                                    sourceSize: Qt.size(28, 28)
                                }

                                Label {
                                    Layout.fillWidth: true
                                    text: card.count > 1 ? qsTr("%1 · %2 new").arg(card.appName).arg(card.count) : card.appName
                                    color: toasts.secondaryColor
                                    font.pixelSize: 11
                                }

                                Text {
                                    text: "close"
                                    color: closeHover.hovered ? toasts.textColor : toasts.tertiaryColor
                                    font.family: toasts.iconFont.family
                                    font.pixelSize: toasts.iconFont.pixelSize

                                    HoverHandler {
                                        id: closeHover

                                        cursorShape: Qt.PointingHandCursor
                                    }

                                    TapHandler {
                                        onTapped: toasts.remove(card.nid)
                                    }
                                }
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: text !== ""
                                text: card.title
                                font.pixelSize: 13
                                font.weight: 600
                            }

                            Label {
                                Layout.fillWidth: true
                                visible: text !== ""
                                text: card.body
                                color: toasts.secondaryColor
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                            }
                        }
                    }

                    HoverHandler {
                        id: cardHover

                        cursorShape: Qt.PointingHandCursor
                    }

                    TapHandler {
                        acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                        onTapped: (eventPoint, button) => {
                            if (button === Qt.LeftButton)
                                center.activate(card.nid)
                            toasts.remove(card.nid)
                        }
                    }

                    // Waits while the pointer rests on the card
                    Timer {
                        interval: toasts.timeout
                        running: !cardHover.hovered
                        onTriggered: toasts.remove(card.nid)
                    }
                }
            }
        }
    }
}
