pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes

// The Notifications widget with its popup replaced by the bar's shared panel (Popout.qml, via
// `property Component popout`): hover it and the panel grows out of the bar. Right-click the bell to open Windows'
// notification center.
Item {
    id: notifications

    component PopupIcons: QtObject {
        property string doNotDisturb
        property string clearAll
        property string dismiss
        property string empty
        property string open
    }

    component Settings: QtObject {
        required property Theme theme

        property bool hideEmpty: false
        // The panel's contents are this wide; the panel adds its own padding around them
        property int popupWidth: 364
        // The panel grows with its notifications up to this height
        property int popupHeight: 544
        // The bell on the bar, drawn in iconFont and the text colour, and the one while Do Not Disturb is on
        property string icon: "notifications"
        property string doNotDisturbIcon: "notifications_off"
        property int iconSize: theme.bar.iconFont.pixelSize
        // Text on the bar takes the theme's colour, and labels the bar's font; parts set in font replace the bar's
        property color textColor: theme.colors.text
        // Glyphs take the theme's icon font, each part unless the widget file sets it
        property font iconFont
        iconFont.family: theme.bar.iconFont.family
        iconFont.weight: theme.bar.iconFont.weight
        iconFont.variableAxes: theme.bar.iconFont.variableAxes
        // The dot on the bar while there are notifications
        property color badgeColor: theme.colors.critical
        // Text in the panel: the theme's font family, in this widget's sizes
        property font popupFont
        popupFont.family: theme.popup.font.family
        popupFont.pixelSize: 13
        property font popupSmallFont
        popupSmallFont.family: theme.popup.font.family
        popupSmallFont.pixelSize: 12
        property font popupTitleFont
        popupTitleFont.family: theme.popup.font.family
        popupTitleFont.pixelSize: 16
        popupTitleFont.weight: 600
        readonly property PopupIcons popupIcons: PopupIcons {
            doNotDisturb: "notifications_off"
            clearAll: "clear_all"
            // The X on each app's group and on each notification
            dismiss: "close"
            empty: "notifications"
            open: "open_in_new"
        }
        property font popupIconFont
        popupIconFont.family: theme.popup.iconFont.family
        popupIconFont.weight: theme.popup.iconFont.weight
        popupIconFont.variableAxes: theme.popup.iconFont.variableAxes
        // The glyph when there are no notifications
        property int emptyIconSize: 28
        // Each app's name over its notifications; each notification's title, age and attribution
        property font appNameFont
        appNameFont.family: theme.popup.font.family
        appNameFont.pixelSize: 12
        appNameFont.weight: 600
        property font notificationTitleFont
        notificationTitleFont.family: theme.popup.font.family
        notificationTitleFont.pixelSize: 13
        notificationTitleFont.weight: 600
        property font timeFont
        timeFont.family: theme.popup.font.family
        timeFont.pixelSize: 11
        property font attributionFont
        attributionFont.family: theme.popup.font.family
        attributionFont.pixelSize: 11
        property color popupSecondaryTextColor: theme.colors.textSecondary
        property color popupTextColor: theme.colors.text
        property color popupSecondaryBackgroundColor: theme.colors.backgroundSecondary
        property color popupDividerColor: theme.colors.divider
        property color popupHoverColor: theme.colors.hover
        property color popupSelectedColor: theme.colors.selected
        property color popupCardColor: theme.colors.card
        property color popupCardBorderColor: theme.colors.cardBorder
    }

    required property BarBase bar
    readonly property Theme theme: bar.theme
    readonly property Settings settings: Settings {
        theme: notifications.theme
    }

    property real now: Date.now()
    readonly property var groups: {
        const groups = []
        const byApp = new Map()
        for (const item of center.notifications) {
            const key = `${item.appId}|${item.appName}`
            let group = byApp.get(key)
            if (!group) {
                group = { key, appId: item.appId, appName: item.appName, icon: item.icon, items: [] }
                byApp.set(key, group)
                groups.push(group)
            }
            group.items.push(item)
        }
        return groups
    }

    // The apps whose groups show all their notifications; the others show the newest over a stack
    property var expanded: ({})
    function toggleGroup(key: string) {
        const next = Object.assign({}, expanded)
        next[key] = !next[key]
        expanded = next
    }

    function age(time: real): string {
        const seconds = Math.max(0, (now - time) / 1000)
        if (seconds < 60) return "now"
        if (seconds < 3600) return `${Math.floor(seconds / 60)}m`
        if (seconds < 86400) return `${Math.floor(seconds / 3600)}h`
        return `${Math.floor(seconds / 86400)}d`
    }

    readonly property bool shown: !settings.hideEmpty || center.notifications.length > 0

    implicitWidth: shown ? label.implicitWidth : 0
    implicitHeight: shown ? label.implicitHeight : 0
    visible: shown
    Accessible.role: Accessible.StaticText
    Accessible.name: `Notifications, ${center.notifications.length}`

    NotificationCenter { id: center }

    // FrameToasts keeps Windows' Do not disturb on "priority" to hide its banners, so only "alarms only" is quiet here
    DoNotDisturb { id: dnd }
    readonly property bool quiet: dnd.status === "alarms"

    Item {
        id: label
        y: Math.round((parent.height - height) / 2)
        implicitWidth: notifications.settings.iconSize
        implicitHeight: notifications.settings.iconSize
        anchors.horizontalCenter: parent.horizontalCenter

        Text {
            text: notifications.quiet ? notifications.settings.doNotDisturbIcon : notifications.settings.icon
            color: notifications.settings.textColor
            font.family: notifications.settings.iconFont.family
            font.weight: notifications.settings.iconFont.weight
            font.variableAxes: notifications.settings.iconFont.variableAxes
            font.pixelSize: notifications.settings.iconSize
        }

        Rectangle {
            objectName: "dot"
            x: parent.width - 6
            y: -1
            width: 6
            height: 6
            radius: 3
            visible: center.notifications.length > 0
            color: notifications.settings.badgeColor
        }
    }

    // The panel opens on hover, so a click is free: a right click opens Windows' notification center
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.RightButton
        onClicked: center.openNotificationCenter()
    }

    component IconButton: Item {
        id: button

        property string glyph
        property int iconSize: 14
        property bool checked: false
        property string tip

        signal clicked

        implicitWidth: iconSize + 12
        implicitHeight: iconSize + 12
        opacity: enabled ? 1 : 0.4
        Accessible.role: Accessible.Button
        Accessible.onPressAction: button.clicked()
        ToolTip.visible: area.containsMouse && tip !== ""
        ToolTip.delay: 500
        ToolTip.text: tip

        Rectangle {
            anchors.fill: parent
            radius: 4
            color: area.containsMouse ? notifications.settings.popupHoverColor : button.checked ? notifications.settings.popupSelectedColor : "transparent"
        }

        Text {
            anchors.centerIn: parent
            text: button.glyph
            color: notifications.settings.popupTextColor
            opacity: button.checked || area.containsMouse ? 1 : 0.6
            font.family: notifications.settings.popupIconFont.family
            font.weight: notifications.settings.popupIconFont.weight
            font.variableAxes: notifications.settings.popupIconFont.variableAxes
            font.pixelSize: button.iconSize
        }

        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            onClicked: button.clicked()
        }
    }

    // A text button in the panel, as the header's "Clear all" and the footer's links
    component TextButton: Rectangle {
        id: textButton

        required property string text
        property string glyph
        signal clicked

        implicitWidth: textRow.implicitWidth + 16
        implicitHeight: 28
        radius: 14
        opacity: enabled ? 1 : 0.4
        color: textArea.containsMouse ? notifications.settings.popupHoverColor : "transparent"
        Accessible.role: Accessible.Button
        Accessible.name: text
        Accessible.onPressAction: textButton.clicked()

        Row {
            id: textRow
            anchors.centerIn: parent
            spacing: 5

            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: textButton.glyph !== ""
                text: textButton.glyph
                color: notifications.settings.popupTextColor
                font.family: notifications.settings.popupIconFont.family
                font.weight: notifications.settings.popupIconFont.weight
                font.variableAxes: notifications.settings.popupIconFont.variableAxes
                font.pixelSize: 14
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: textButton.text
                color: textArea.containsMouse ? notifications.settings.popupTextColor : notifications.settings.popupSecondaryTextColor
                font: notifications.settings.popupSmallFont
            }
        }
        MouseArea {
            id: textArea
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: textButton.clicked()
        }
    }

    Process {
        id: windowsSettings
        command: ["explorer.exe", "ms-settings:notifications"]
    }

    property Component popout: Component {
        ColumnLayout {
            id: popupContent

            readonly property real listHeight: notifications.groups.length > 0
                ? Math.min(column.implicitHeight, notifications.settings.popupHeight - header.implicitHeight
                    - quietBanner.implicitHeight - footer.implicitHeight - 28) : 140

            spacing: 0

            // The panel only loads this while it shows, so the clock and the refresh only run then
            Component.onCompleted: {
                notifications.now = Date.now()
                center.refresh()
            }

            Timer {
                interval: 30000
                repeat: true
                running: true
                onTriggered: notifications.now = Date.now()
            }

            // The title with the count, and Clear all
            RowLayout {
                id: header
                Layout.fillWidth: true
                Layout.preferredWidth: notifications.settings.popupWidth
                Layout.leftMargin: 4
                Layout.bottomMargin: 10
                spacing: 8

                Text {
                    text: qsTr("Notifications")
                    color: notifications.settings.popupTextColor
                    font: notifications.settings.popupTitleFont
                }
                Rectangle {
                    visible: center.notifications.length > 0
                    implicitWidth: Math.max(20, countText.implicitWidth + 12)
                    implicitHeight: 20
                    radius: 10
                    color: notifications.settings.popupSelectedColor

                    Text {
                        id: countText
                        anchors.centerIn: parent
                        text: center.notifications.length
                        color: notifications.settings.popupTextColor
                        font: notifications.settings.timeFont
                    }
                }
                Item {
                    Layout.fillWidth: true
                }
                IconButton {
                    visible: dnd.available
                    glyph: notifications.quiet ? notifications.settings.popupIcons.doNotDisturb : notifications.settings.popupIcons.empty
                    checked: notifications.quiet
                    tip: notifications.quiet ? qsTr("Turn off do not disturb") : qsTr("Do not disturb")
                    onClicked: dnd.setStatus(notifications.quiet ? "priority" : "alarms")
                    Accessible.name: tip
                }
                TextButton {
                    visible: center.notifications.length > 0
                    glyph: notifications.settings.popupIcons.clearAll
                    text: qsTr("Clear all")
                    onClicked: center.clearAll()
                }
            }

            // While do not disturb is on, so it's clear why no pop-ups show
            Rectangle {
                id: quietBanner
                Layout.fillWidth: true
                Layout.bottomMargin: visible ? 10 : 0
                visible: notifications.quiet
                implicitHeight: visible ? 36 : 0
                radius: 10
                color: notifications.settings.popupSelectedColor

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 4
                    spacing: 8

                    Text {
                        text: notifications.settings.popupIcons.doNotDisturb
                        color: notifications.settings.popupTextColor
                        font.family: notifications.settings.popupIconFont.family
                        font.weight: notifications.settings.popupIconFont.weight
                        font.variableAxes: notifications.settings.popupIconFont.variableAxes
                        font.pixelSize: 16
                    }
                    Text {
                        Layout.fillWidth: true
                        text: qsTr("Do not disturb is on")
                        color: notifications.settings.popupTextColor
                        font: notifications.settings.popupSmallFont
                        elide: Text.ElideRight
                    }
                    TextButton {
                        text: qsTr("Turn off")
                        onClicked: dnd.setStatus("priority")
                    }
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: popupContent.listHeight

                Column {
                    anchors.centerIn: parent
                    width: parent.width - 32
                    spacing: 10
                    visible: notifications.groups.length === 0

                    Rectangle {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: 56
                        height: 56
                        radius: 28
                        color: notifications.settings.popupSecondaryBackgroundColor

                        Text {
                            anchors.centerIn: parent
                            text: center.allowed ? "notifications_active" : notifications.settings.popupIcons.doNotDisturb
                            color: notifications.settings.popupSecondaryTextColor
                            font.family: notifications.settings.popupIconFont.family
                            font.weight: notifications.settings.popupIconFont.weight
                            font.variableAxes: notifications.settings.popupIconFont.variableAxes
                            font.pixelSize: notifications.settings.emptyIconSize
                        }
                    }
                    Text {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.WordWrap
                        text: center.allowed ? qsTr("You're all caught up")
                            : qsTr("Notification access is turned off in Windows privacy settings")
                        color: notifications.settings.popupSecondaryTextColor
                        font: notifications.settings.popupFont
                    }
                }

                Flickable {
                    id: list
                    anchors.fill: parent
                    visible: notifications.groups.length > 0
                    contentHeight: column.implicitHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    // Over the cards' right edge while the list scrolls or the pointer is on it. The cards keep one width:
                    // making room only while the list overflows changes their height, and so the panel's, in a loop
                    ScrollBar.vertical: ScrollBar {}

                    Column {
                        id: column
                        width: Math.max(0, list.width - 6)
                        spacing: 14

                        Repeater {
                            model: notifications.groups
                            delegate: Column {
                                id: group
                                required property var modelData
                                readonly property bool open: notifications.expanded[modelData.key] === true
                                readonly property int hidden: open ? 0 : modelData.items.length - 1
                                width: column.width
                                spacing: 6

                                // The app's name; its button shows or hides the older notifications
                                RowLayout {
                                    width: parent.width
                                    spacing: 8

                                    Image {
                                        Layout.leftMargin: 4
                                        Layout.preferredWidth: 16
                                        Layout.preferredHeight: 16
                                        visible: group.modelData.icon !== ""
                                        source: group.modelData.icon
                                        sourceSize: Qt.size(16, 16)
                                    }
                                    Text {
                                        Layout.fillWidth: true
                                        text: group.modelData.appName || qsTr("Other")
                                        textFormat: Text.PlainText
                                        color: notifications.settings.popupSecondaryTextColor
                                        font: notifications.settings.appNameFont
                                        elide: Text.ElideRight
                                    }
                                    TextButton {
                                        visible: group.modelData.items.length > 1
                                        glyph: group.open ? "expand_less" : "expand_more"
                                        text: group.open ? qsTr("Show less") : qsTr("%1 more").arg(group.hidden)
                                        onClicked: notifications.toggleGroup(group.modelData.key)
                                    }
                                    IconButton {
                                        glyph: notifications.settings.popupIcons.dismiss
                                        iconSize: 12
                                        tip: qsTr("Clear %1").arg(group.modelData.appName || qsTr("these"))
                                        onClicked: center.clearApp(group.modelData.appId)
                                        Accessible.name: tip
                                    }
                                }

                                Repeater {
                                    model: group.open ? group.modelData.items : group.modelData.items.slice(0, 1)
                                    delegate: Item {
                                        id: card
                                        required property var modelData
                                        required property int index
                                        // The newest card of a closed group shows the others stacked under it
                                        readonly property bool stacked: index === 0 && group.hidden > 0
                                        width: group.width
                                        height: face.height + (stacked ? 8 : 0)

                                        Rectangle {
                                            visible: card.stacked
                                            x: 12
                                            y: 8
                                            width: parent.width - 24
                                            height: face.height
                                            radius: 10
                                            color: notifications.settings.popupCardColor
                                            border.width: 1
                                            border.color: notifications.settings.popupCardBorderColor
                                            opacity: 0.6
                                        }

                                        Rectangle {
                                            id: face
                                            width: parent.width
                                            height: body.implicitHeight + 20
                                            radius: 10
                                            color: hover.hovered ? Qt.tint(notifications.settings.popupCardColor, notifications.settings.popupHoverColor) : notifications.settings.popupCardColor
                                            border.width: 1
                                            border.color: notifications.settings.popupCardBorderColor
                                            Accessible.role: Accessible.Button
                                            Accessible.name: `${card.modelData.title}. ${card.modelData.body}`
                                            Accessible.onPressAction: center.activate(card.modelData.id)

                                            HoverHandler {
                                                id: hover
                                            }
                                            // A click opens it, a middle click dismisses it
                                            MouseArea {
                                                anchors.fill: parent
                                                acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: mouse => mouse.button === Qt.MiddleButton
                                                    ? center.dismiss(card.modelData.id) : center.activate(card.modelData.id)
                                            }

                                            ColumnLayout {
                                                id: body
                                                x: 10
                                                y: 10
                                                width: parent.width - 20
                                                spacing: 8

                                                Image {
                                                    Layout.fillWidth: true
                                                    Layout.preferredHeight: Math.round(width / 2)
                                                    visible: card.modelData.hero !== ""
                                                    source: card.modelData.hero
                                                    sourceSize.width: width * 2
                                                    fillMode: Image.PreserveAspectCrop
                                                    asynchronous: true
                                                    clip: true
                                                }

                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    spacing: 10

                                                    Item {
                                                        Layout.preferredWidth: 36
                                                        Layout.preferredHeight: 36
                                                        Layout.alignment: Qt.AlignTop
                                                        visible: card.modelData.logo !== ""
                                                        Image {
                                                            id: logo
                                                            anchors.fill: parent
                                                            visible: !card.modelData.logoCircle
                                                            source: card.modelData.logo
                                                            sourceSize: Qt.size(72, 72)
                                                            fillMode: Image.PreserveAspectCrop
                                                            asynchronous: true
                                                        }
                                                        MultiEffect {
                                                            anchors.fill: parent
                                                            visible: card.modelData.logoCircle
                                                            source: logo
                                                            maskEnabled: true
                                                            maskSource: circle
                                                        }
                                                        Rectangle {
                                                            id: circle
                                                            anchors.fill: parent
                                                            radius: width / 2
                                                            visible: false
                                                            layer.enabled: true
                                                        }
                                                    }

                                                    ColumnLayout {
                                                        Layout.fillWidth: true
                                                        spacing: 2

                                                        RowLayout {
                                                            Layout.fillWidth: true
                                                            spacing: 6

                                                            Text {
                                                                Layout.fillWidth: true
                                                                text: card.modelData.title || group.modelData.appName
                                                                textFormat: Text.PlainText
                                                                color: notifications.settings.popupTextColor
                                                                font: notifications.settings.notificationTitleFont
                                                                elide: Text.ElideRight
                                                            }
                                                            Text {
                                                                text: notifications.age(card.modelData.time)
                                                                color: notifications.settings.popupSecondaryTextColor
                                                                font: notifications.settings.timeFont
                                                            }
                                                            // Always there, so dismissing doesn't wait for a hover
                                                            IconButton {
                                                                implicitWidth: 22
                                                                implicitHeight: 22
                                                                glyph: notifications.settings.popupIcons.dismiss
                                                                iconSize: 12
                                                                tip: qsTr("Dismiss")
                                                                onClicked: center.dismiss(card.modelData.id)
                                                                Accessible.name: tip
                                                            }
                                                        }
                                                        Text {
                                                            Layout.fillWidth: true
                                                            visible: text !== ""
                                                            text: card.modelData.body
                                                            textFormat: Text.PlainText
                                                            color: notifications.settings.popupSecondaryTextColor
                                                            font: notifications.settings.popupSmallFont
                                                            wrapMode: Text.Wrap
                                                            maximumLineCount: 4
                                                            elide: Text.ElideRight
                                                        }
                                                        Text {
                                                            Layout.fillWidth: true
                                                            visible: text !== ""
                                                            text: card.modelData.attribution
                                                            textFormat: Text.PlainText
                                                            color: notifications.settings.popupSecondaryTextColor
                                                            font: notifications.settings.attributionFont
                                                            elide: Text.ElideRight
                                                        }
                                                    }
                                                }

                                                Image {
                                                    Layout.fillWidth: true
                                                    Layout.preferredHeight: Math.min(160, implicitHeight * width / Math.max(1, implicitWidth))
                                                    visible: card.modelData.image !== ""
                                                    source: card.modelData.image
                                                    sourceSize.width: width * 2
                                                    fillMode: Image.PreserveAspectFit
                                                    horizontalAlignment: Image.AlignLeft
                                                    asynchronous: true
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Windows' notification settings and its notification center
            RowLayout {
                id: footer
                Layout.fillWidth: true
                Layout.topMargin: 10
                spacing: 4

                TextButton {
                    glyph: "settings"
                    text: qsTr("Settings")
                    onClicked: windowsSettings.start()
                }
                Item {
                    Layout.fillWidth: true
                }
                TextButton {
                    glyph: notifications.settings.popupIcons.open
                    text: qsTr("Notification center")
                    onClicked: center.openNotificationCenter()
                }
            }
        }
    }
}
