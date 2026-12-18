pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameTaskbar"

// The window in front, for a vertical bar: its icon over its title turned on its side. Its app, title and a live
// preview show in the bar's shared panel (Popout.qml, via `property Component popout`). Middle-click to close it;
// right-click for its app's details (AppInfo.qml) in the panel instead.
Item {
    id: activeWindow

    required property BarBase bar
    readonly property Theme theme: bar.theme

    property int iconSize: 18
    // Longest the title runs along the bar before it ends in an ellipsis, in pixels
    property int maxTitleLength: 180
    // Width of the preview in the panel; its height follows the window's shape
    property int previewWidth: 320
    property int previewMaxHeight: 240
    property list<string> ignoreProcesses: []
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property font titleFont
    titleFont.family: theme.bar.font.family
    titleFont.pixelSize: 12
    titleFont.weight: 500
    property font popupFont
    popupFont.family: theme.popup.font.family
    popupFont.pixelSize: 12

    readonly property bool vertical: bar?.vertical ?? true
    readonly property var win: tracker.window

    // A right-click turns the panel to the app's details
    property bool info: false
    property Component popout: Component {
        ColumnLayout {
            Component.onDestruction: if (activeWindow) activeWindow.info = false

            // Loaded only on a right-click, as it asks Windows for the app's processes
            Loader {
                active: activeWindow.info
                visible: active
                sourceComponent: AppInfo {
                    service: apps
                    app: apps.apps.find(app => app.windows.some(window => window.hwnd === activeWindow.win.hwnd)) ?? null
                    name: activeWindow.win.app_name ?? ""
                    icon: tracker.icon
                    process: activeWindow.win.process?.name ?? ""
                    panelWidth: activeWindow.previewWidth
                    textColor: activeWindow.textColor
                    secondaryColor: activeWindow.secondaryColor
                    fontFamily: activeWindow.popupFont.family
                    iconFamily: activeWindow.theme.popup.iconFont.family
                }
            }

            ColumnLayout {
                visible: !activeWindow.info
                spacing: 10

                RowLayout {
                    spacing: 10

                    Image {
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 32
                        source: tracker.icon
                        sourceSize: Qt.size(32, 32)
                        smooth: true
                    }

                    ColumnLayout {
                        spacing: 2

                        Text {
                            Layout.maximumWidth: activeWindow.previewWidth - 42
                            text: activeWindow.win.app_name || activeWindow.win.process?.name || ""
                            elide: Text.ElideRight
                            color: activeWindow.textColor
                            font.family: activeWindow.popupFont.family
                            font.pixelSize: 14
                            font.weight: 600
                        }

                        Text {
                            Layout.maximumWidth: activeWindow.previewWidth - 42
                            text: activeWindow.win.title ?? ""
                            elide: Text.ElideRight
                            color: activeWindow.secondaryColor
                            font.family: activeWindow.popupFont.family
                            font.pixelSize: 12
                        }
                    }
                }

                WindowThumbnail {
                    id: preview

                    readonly property real aspect: sourceWidth > 0 && sourceHeight > 0 ? sourceWidth / sourceHeight : 16 / 9

                    Layout.preferredWidth: Math.min(activeWindow.previewWidth, activeWindow.previewMaxHeight * aspect)
                    Layout.preferredHeight: Layout.preferredWidth / aspect
                    Layout.alignment: Qt.AlignHCenter
                    hwnd: activeWindow.win.hwnd ?? 0
                }
            }
        }
    }

    implicitWidth: vertical ? Math.max(icon.width, title.height) : icon.width + 6 + title.width
    implicitHeight: !tracker.hasWindow ? 0 : vertical ? icon.height + 8 + title.width : Math.max(icon.height, title.height)
    visible: tracker.hasWindow

    ActiveWindowTracker {
        id: tracker

        screenName: activeWindow.bar?.screenName ?? ""
        ignoreProcesses: activeWindow.ignoreProcesses
    }

    // To close the window on a middle-click, and for its app's details
    TaskbarApps {
        id: apps
    }

    TapHandler {
        acceptedButtons: Qt.MiddleButton
        onTapped: if (activeWindow.win.hwnd) apps.close(activeWindow.win.hwnd)
    }
    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: activeWindow.info = !activeWindow.info
    }

    Image {
        id: icon

        anchors.horizontalCenter: activeWindow.vertical ? parent.horizontalCenter : undefined
        anchors.verticalCenter: activeWindow.vertical ? undefined : parent.verticalCenter
        width: activeWindow.iconSize
        height: activeWindow.iconSize
        sourceSize: Qt.size(activeWindow.iconSize, activeWindow.iconSize)
        source: tracker.icon
        smooth: true
    }

    // Laid out horizontally and turned a quarter so it reads top to bottom on a vertical bar; its width is its
    // length along the bar
    Text {
        id: title

        width: Math.min(implicitWidth, activeWindow.maxTitleLength)
        rotation: activeWindow.vertical ? 90 : 0
        x: activeWindow.vertical ? (activeWindow.width - width) / 2 : icon.width + 6
        y: activeWindow.vertical ? icon.height + 8 + (width - height) / 2 : (activeWindow.height - height) / 2
        text: tracker.text
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: activeWindow.textColor
        font: activeWindow.titleFont
    }
}
