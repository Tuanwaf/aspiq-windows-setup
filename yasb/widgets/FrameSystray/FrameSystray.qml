pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes

// System tray for the bar: pinned icons sit on the bar, the rest show in the bar's shared panel (Popout.qml, via
// `property Component popout`). Left/right/middle click go to the app, like the Windows tray. The pin on an icon in
// the panel pins it to the bar; Ctrl+click an icon, on the bar or in the panel, to pin or unpin it. Drag icons to reorder them, or between the bar and the
// panel to pin or unpin them; YASB keeps the order (drag and drop as in YASB's own Systray widget).
Item {
    id: root

    component Settings: QtObject {
        required property Theme theme

        // App icons never shown, by program name without .exe, such as ["discord", "OneDrive"]
        property var hideIcons: []
        // Windows' own battery, volume and network icons
        property bool showBattery: false
        property bool showVolume: false
        property bool showNetwork: false
        // Icon size and the space between icons on the bar, in pixels
        property int iconSize: 18
        property int iconSpacing: 8
        // The panel: icons per row, and the padding around each icon
        property int popoutColumns: 5
        property int popoutCellPadding: 8
        property color textColor: theme.colors.text
        property color secondaryColor: theme.colors.textSecondary
        property color tertiaryColor: theme.colors.textTertiary
        property color hoverColor: theme.colors.hover
        property real hoverRadius: 8
        property font popupFont
        popupFont.family: theme.popup.font.family
        popupFont.pixelSize: 12
    }

    // One tray icon, used on the bar and in the panel
    component TrayIcon: Item {
        id: cell

        required property var model
        property int padding: 0
        // In the panel, where a pin shows on the icon under the pointer
        property bool inPanel: false

        implicitWidth: root.settings.iconSize + padding * 2
        implicitHeight: root.settings.iconSize + padding * 2

        Rectangle {
            anchors.fill: parent
            radius: root.settings.hoverRadius
            color: root.settings.hoverColor
            visible: hover.hovered && !root.dragging
        }

        Image {
            anchors.centerIn: parent
            width: root.settings.iconSize
            height: root.settings.iconSize
            source: cell.model.source
            sourceSize: Qt.size(root.settings.iconSize * 2, root.settings.iconSize * 2)
            fillMode: Image.PreserveAspectFit
            smooth: true
        }

        // Pins the icon to the bar
        Rectangle {
            id: pin

            anchors.top: parent.top
            anchors.right: parent.right
            width: 16
            height: 16
            radius: 8
            visible: cell.inPanel && hover.hovered && !root.dragging
            color: root.theme.colors.accent
            Accessible.role: Accessible.Button
            Accessible.name: qsTr("Pin %1 to the bar").arg(cell.model.tip)

            Text {
                anchors.centerIn: parent
                text: "keep"
                color: root.theme.colors.textOnAccent
                font.family: root.theme.popup.iconFont.family
                font.pixelSize: 12
            }
        }

        Drag.active: dragHandler.active
        Drag.dragType: Drag.Automatic
        Drag.supportedActions: Qt.MoveAction
        Drag.keys: [root.mimeType]
        Drag.mimeData: ({ [root.mimeType]: String(cell.model.iconId) })
        Drag.imageSource: cell.model.source
        Drag.imageSourceSize: Qt.size(root.settings.iconSize, root.settings.iconSize)
        Drag.hotSpot: Qt.point(root.settings.iconSize / 2, root.settings.iconSize / 2)
        Drag.onDragStarted: root.dragging = true
        Drag.onDragFinished: root.dragging = false
        opacity: Drag.active ? 0.3 : 1

        HoverHandler {
            id: hover

            cursorShape: Qt.PointingHandCursor
            // The icon's name shows in the panel's header while the pointer is on it
            onHoveredChanged: {
                if (hovered)
                    root.hoverTip = cell.model.tip
                else if (root.hoverTip === cell.model.tip)
                    root.hoverTip = ""
            }
        }

        TapHandler {
            id: tap

            acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
            onTapped: (point, button) => {
                const onPin = pin.visible && pin.contains(pin.mapFromItem(cell, tap.point.position))
                if (button === Qt.LeftButton && (onPin || (tap.point.modifiers & Qt.ControlModifier)))
                    tray.togglePinned(cell.model.iconId)
                else
                    tray.click(cell.model.iconId, button)
            }
        }

        DragHandler {
            id: dragHandler

            target: null
            acceptedButtons: Qt.LeftButton
        }
    }

    required property BarBase bar
    readonly property Theme theme: bar.theme
    readonly property Settings settings: Settings {
        theme: root.theme
    }

    property string hoverTip: ""
    readonly property string mimeType: "application/x-yasb-systray-icon"
    // While an icon is dragged, from the bar or the panel
    property bool dragging: false

    // The drop index in repeater order, including the dragged icon. Icons run by row or column
    function dropIndex(repeater: Repeater, area: Item, x: real, y: real, inColumns: bool): int {
        for (let index = 0; index < repeater.count; ++index) {
            const icon = repeater.itemAt(index)
            if (!icon)
                continue
            const point = icon.mapFromItem(area, x, y)
            const along = inColumns ? point.y : point.x
            const across = inColumns ? point.x : point.y
            const length = inColumns ? icon.height : icon.width
            const thickness = inColumns ? icon.width : icon.height
            if (across < 0 || (across < thickness && along < length / 2))
                return index
        }
        return repeater.count
    }

    function dropIcon(drop: var, pinned: bool, repeater: Repeater, area: Item, inColumns: bool) {
        const iconId = parseInt(drop.getDataAsString(mimeType))
        tray.moveIcon(iconId, pinned, dropIndex(repeater, area, drop.x, drop.y, inColumns))
        drop.accept(Qt.MoveAction)
        // Moving to the other list destroys the dragged icon before its Drag.onDragFinished runs
        dragging = false
    }
    // Read by Popout.qml (with the patch): keeps the panel open while an app's tray menu is showing
    readonly property bool keepOpen: tray.menuOpen || dragging

    // Points away from the bar, toward where the panel opens
    readonly property string chevron: bar.edge === "left" ? "chevron_right"
        : bar.edge === "right" ? "chevron_left"
        : bar.edge === "bottom" ? "expand_less" : "expand_more"

    property Component popout: Component {
        // The panel's icons, under a drop area as big as the panel's contents
        Item {
            implicitWidth: panelColumn.implicitWidth
            implicitHeight: panelColumn.implicitHeight

            DropArea {
                anchors.fill: parent
                keys: [root.mimeType]
                onDropped: drop => root.dropIcon(drop, false, hiddenIcons, this, false)
            }

        ColumnLayout {
            id: panelColumn

            anchors.fill: parent
            spacing: 8

            GridLayout {
                id: hiddenGrid

                visible: tray.unpinnedIcons.count > 0
                columns: root.settings.popoutColumns
                rowSpacing: 0
                columnSpacing: 0

                Repeater {
                    id: hiddenIcons

                    model: tray.unpinnedIcons

                    delegate: TrayIcon {
                        padding: root.settings.popoutCellPadding
                        inPanel: true
                    }
                }
            }

            Text {
                visible: tray.unpinnedIcons.count === 0
                text: root.dragging ? "Drop here to hide it" : "No hidden icons"
                color: root.settings.tertiaryColor
                font.family: root.settings.popupFont.family
                font.pixelSize: 12
            }

            // The icon's name under the pointer, or how to pin, on one line that scrolls when it's longer
            Item {
                id: tipLine

                Layout.preferredWidth: hiddenGrid.implicitWidth
                implicitHeight: tip.implicitHeight
                visible: tray.unpinnedIcons.count > 0
                clip: true

                Text {
                    id: tip

                    readonly property real overflow: Math.max(0, implicitWidth - tipLine.width)

                    text: root.hoverTip || qsTr("Pin an icon with its pin or by dragging it to the bar; Ctrl+click it there to unpin")
                    color: root.settings.tertiaryColor
                    font.family: root.settings.popupFont.family
                    font.pixelSize: 10
                    // Starts over from the left for each new text
                    onTextChanged: {
                        x = 0
                        if (scroll.running)
                            scroll.restart()
                    }

                    // There and back, with a pause at each end; speed of about 30 pixels a second
                    SequentialAnimation on x {
                        id: scroll

                        running: tip.overflow > 0 && tipLine.visible
                        loops: Animation.Infinite
                        PauseAnimation { duration: 1200 }
                        NumberAnimation { to: -tip.overflow; duration: tip.overflow * 33 }
                        PauseAnimation { duration: 1200 }
                        NumberAnimation { to: 0; duration: tip.overflow * 33 }
                    }
                }
            }
        }
        }
    }

    implicitWidth: group.implicitWidth
    implicitHeight: group.implicitHeight + (bar.vertical ? 8 : 0)

    SystrayModel {
        id: tray

        screenName: root.bar.screenName
        hideIcons: root.settings.hideIcons
        showBattery: root.settings.showBattery
        showVolume: root.settings.showVolume
        showNetwork: root.settings.showNetwork
    }

    // Apps add their icons when Explorer asks; ones that added them before YASB (re)started are asked again, once
    Timer {
        interval: 5000
        running: true
        onTriggered: tray.refresh()
    }

    DropArea {
        anchors.fill: group
        anchors.margins: -4
        keys: [root.mimeType]
        onDropped: drop => root.dropIcon(drop, true, pinnedIcons, this, root.bar.vertical)
    }

    GridLayout {
        id: group

        anchors.centerIn: parent
        flow: root.bar.vertical ? GridLayout.TopToBottom : GridLayout.LeftToRight
        columns: root.bar.vertical ? 1 : 1000
        rows: root.bar.vertical ? 1000 : 1
        rowSpacing: root.settings.iconSpacing
        columnSpacing: root.settings.iconSpacing

        Repeater {
            id: pinnedIcons

            model: tray.pinnedIcons

            delegate: TrayIcon {
                Layout.alignment: Qt.AlignCenter
            }
        }

        // Also the hover target for the panel when no icon is pinned
        Text {
            Layout.alignment: Qt.AlignCenter
            visible: tray.unpinnedIcons.count > 0
            text: root.chevron
            color: root.theme.colors.text
            font.family: root.theme.bar.iconFont.family
            font.weight: root.theme.bar.iconFont.weight
            font.pixelSize: root.theme.bar.iconFont.pixelSize
        }
    }
}
