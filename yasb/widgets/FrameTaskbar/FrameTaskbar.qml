pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"

// A taskbar for the frame: the pinned apps and the open windows of this screen, on every
// workspace, one icon per app, loose on the bar. A dot toward the screen's edge marks an app with windows, and a
// longer one in the accent colour the app in front. Resting the pointer on an icon shows its windows, live, in the bar's shared panel (Popout.qml, via
// `popoutParts` in frame.qml); click one there to switch to it. Click an icon to switch to its window (again to
// minimize it), or to start a pinned app; middle-click starts another one; right-click shows the app's details
// (AppInfo.qml) in the panel instead.
// Off until it's turned on in the welcome guide's settings.
Item {
    id: taskbar

    required property BarBase bar
    readonly property Theme theme: bar.theme

    property bool on: ThemeSettings.taskbar
    property int iconSize: 16
    // Room for each icon, and between them, in pixels
    property int itemSize: 26
    property int spacing: 8
    // Width of the window previews in the panel; their height follows each window's shape
    property int previewWidth: 280
    property int previewMaxHeight: 180
    // At most this many windows of one app in the panel
    property int maxPreviews: 4
    property list<string> ignoreProcesses: []
    property color activeColor: theme.colors.accent
    property color dotColor: theme.colors.textSecondary
    property color hoverColor: Qt.alpha(theme.colors.text, 0.1)
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property font popupFont
    popupFont.family: theme.popup.font.family
    popupFont.pixelSize: 12
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    iconFont.pixelSize: 16
    property int animationDuration: 320

    readonly property bool vertical: bar?.vertical ?? true
    readonly property bool shown: on && apps.apps.length > 0
    // Each icon has its own panel
    readonly property var popoutParts: {
        const parts = []
        for (let i = 0; i < list.children.length; i++) {
            if (list.children[i].popout)
                parts.push(list.children[i])
        }
        return parts
    }

    // An icon's URL ends with the revision it was made in; this loads the icon again once YASB has finished it, as a
    // newly pinned app's
    function iconUrl(url: string): string {
        return url ? url.replace(/\/\d+$/, "/" + apps.iconRevision) : ""
    }

    // Apps that set their own ID, such as Steam (no "!" in it, unlike Store apps), start through the Apps folder:
    // YASB opens such an ID as a file, which fails
    function launch(id: string) {
        const aumid = /^aumid:([^!|]+)$/.exec(id)
        if (!aumid)
            return apps.launch(id)
        starter.command = ["explorer.exe", "shell:AppsFolder\\" + aumid[1]]
        starter.run()
    }

    Process {
        id: starter
    }

    // Customised: the drag of a pinned app (see the button's DragHandler)
    property string dragId: ""
    property int dragFrom: -1
    property int dragTo: -1
    // Released at a new place, until the bar shows the new order
    property bool dragHeld: false
    property bool animateSlide: false
    readonly property real step: itemSize + spacing
    readonly property int pinnedCount: apps.apps.filter(app => app.pinned).length

    function clearDrag() {
        animateSlide = false
        dragHeld = false
        dragId = ""
        dragFrom = -1
        dragTo = -1
    }

    // The new order arrived: the icons are in their places, so the drag's offsets go without sliding
    Connections {
        target: apps

        function onAppsChanged() {
            if (taskbar.dragHeld)
                taskbar.clearDrag()
        }
    }

    // Lets a dropped icon finish gliding into its place, and clears the drag if the new order never comes
    Timer {
        id: dragRelease

        interval: 600
        onTriggered: taskbar.clearDrag()
    }

    implicitWidth: !shown ? 0 : list.implicitWidth
    implicitHeight: !shown ? 0 : list.implicitHeight
    visible: shown

    TaskbarApps {
        id: apps

        screenName: taskbar.bar?.screenName ?? ""
        // komorebi cloaks the windows of the other workspaces; they stay listed
        onlyVisible: false
        ignoreProcesses: taskbar.ignoreProcesses
    }

    Flow {
        id: list

        anchors.centerIn: parent
        flow: taskbar.vertical ? Flow.TopToBottom : Flow.LeftToRight
        spacing: taskbar.spacing

        Repeater {
            model: taskbar.shown ? apps.apps : []

            delegate: AbstractButton {
                id: button

                required property var modelData
                readonly property var windows: modelData.windows
                readonly property bool active: windows.some(window => window.active)
                readonly property bool flashing: windows.some(window => window.flashing)
                readonly property string name: modelData.name || windows[0]?.title || ""

                // A right-click turns the panel to the app's details
                property bool info: false
                property Component popout: Component {
                    ColumnLayout {
                        // The button can go first, when its app closed
                        Component.onDestruction: if (button) button.info = false

                        // Loaded only on a right-click, as it asks Windows for the app's processes
                        Loader {
                            active: button.info
                            visible: active
                            sourceComponent: AppInfo {
                                service: apps
                                pinnable: true
                                app: button.modelData
                                panelWidth: taskbar.previewWidth
                                textColor: taskbar.textColor
                                secondaryColor: taskbar.secondaryColor
                                fontFamily: taskbar.popupFont.family
                                iconFamily: taskbar.iconFont.family
                            }
                        }

                        ColumnLayout {
                            visible: !button.info
                            spacing: 10

                            // Only for a pinned app without windows; each window has its own title below
                            RowLayout {
                                visible: button.windows.length === 0
                                spacing: 10

                                Image {
                                    Layout.preferredWidth: 24
                                    Layout.preferredHeight: 24
                                    // The button can go first, when the app closes
                                    source: taskbar.iconUrl(button?.modelData?.icon ?? "")
                                    sourceSize: Qt.size(24, 24)
                                    smooth: true
                                }
                                Text {
                                    Layout.maximumWidth: taskbar.previewWidth - 34
                                    text: button.name
                                    elide: Text.ElideRight
                                    color: taskbar.textColor
                                    font.family: taskbar.popupFont.family
                                    font.pixelSize: 14
                                    font.weight: 600
                                }
                            }

                            Text {
                                visible: button.windows.length === 0
                                text: qsTr("Pinned · click to start")
                                color: taskbar.secondaryColor
                                font: taskbar.popupFont
                            }

                            Repeater {
                                model: button.windows.slice(0, taskbar.maxPreviews)

                                delegate: ColumnLayout {
                                    id: entry

                                    required property var modelData

                                    spacing: 6

                                    RowLayout {
                                        Layout.preferredWidth: taskbar.previewWidth
                                        spacing: 8

                                        Image {
                                            Layout.preferredWidth: 16
                                            Layout.preferredHeight: 16
                                            source: taskbar.iconUrl(entry.modelData.icon || button.modelData.icon)
                                            sourceSize: Qt.size(16, 16)
                                            smooth: true
                                        }
                                        Text {
                                            Layout.fillWidth: true
                                            text: entry.modelData.title
                                            elide: Text.ElideRight
                                            color: entry.modelData.active ? taskbar.textColor : taskbar.secondaryColor
                                            font.family: taskbar.popupFont.family
                                            font.pixelSize: 12
                                            font.weight: entry.modelData.active ? 600 : 400
                                        }
                                        // Closes the window, as its own close button does
                                        Rectangle {
                                            implicitWidth: 22
                                            implicitHeight: 22
                                            radius: 11
                                            color: Qt.alpha(taskbar.textColor, closeHover.hovered ? 0.18 : 0.08)
                                            Accessible.role: Accessible.Button
                                            Accessible.name: qsTr("Close %1").arg(entry.modelData.title)

                                            Text {
                                                anchors.centerIn: parent
                                                text: "close"
                                                color: closeHover.hovered ? taskbar.textColor : taskbar.secondaryColor
                                                font.family: taskbar.iconFont.family
                                                font.pixelSize: taskbar.iconFont.pixelSize
                                            }
                                            HoverHandler {
                                                id: closeHover
                                                cursorShape: Qt.PointingHandCursor
                                            }
                                            TapHandler {
                                                onTapped: apps.close(entry.modelData.hwnd)
                                            }
                                        }
                                    }
                                    WindowThumbnail {
                                        readonly property real aspect: sourceWidth > 0 && sourceHeight > 0 ? sourceWidth / sourceHeight : 16 / 9

                                        Layout.preferredWidth: Math.min(taskbar.previewWidth, taskbar.previewMaxHeight * aspect)
                                        Layout.preferredHeight: Layout.preferredWidth / aspect
                                        Layout.alignment: Qt.AlignHCenter
                                        // A minimized window has nothing to show
                                        hwnd: entry.modelData.minimized ? 0 : entry.modelData.hwnd
                                        visible: !entry.modelData.minimized

                                        HoverHandler {
                                            cursorShape: Qt.PointingHandCursor
                                        }
                                        TapHandler {
                                            onTapped: apps.focus(entry.modelData.hwnd)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                implicitWidth: taskbar.itemSize
                implicitHeight: taskbar.itemSize
                hoverEnabled: true
                Accessible.name: name

                // Customised: drag a pinned app along the bar to move it among the pinned ones. The icon follows the
                // pointer, the pinned icons it passes slide aside to make room, and on release it settles into the gap.
                readonly property int pinIndex: modelData.pinned === true
                    ? apps.apps.filter(app => app.pinned).findIndex(app => app.id === modelData.id) : -1
                readonly property bool dragged: taskbar.dragId !== "" && taskbar.dragId === modelData.id
                // Another pinned icon between where the dragged one started and where it is now moves one step back
                readonly property real slideShift: taskbar.dragId === "" || dragged || pinIndex === -1 ? 0
                    : taskbar.dragFrom < pinIndex && pinIndex <= taskbar.dragTo ? -taskbar.step
                    : taskbar.dragTo <= pinIndex && pinIndex < taskbar.dragFrom ? taskbar.step : 0
                readonly property real shift: !dragged ? slideShift
                    : pinDrag.active ? pinDrag.travel : (taskbar.dragTo - taskbar.dragFrom) * taskbar.step
                z: dragged ? 10 : 0
                transform: Translate {
                    x: taskbar.vertical ? 0 : button.shift
                    y: taskbar.vertical ? button.shift : 0

                    // Slides, except for the dragged icon while it follows the pointer, and when the drag is cleared
                    // as the bar takes the new order (the icons are already in their places then)
                    Behavior on x {
                        enabled: taskbar.animateSlide && !(button.dragged && pinDrag.active)
                        NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                    }
                    Behavior on y {
                        enabled: taskbar.animateSlide && !(button.dragged && pinDrag.active)
                        NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                    }
                }
                DragHandler {
                    id: pinDrag

                    // How far the icon has travelled, kept here as activeTranslation is reset when the drag ends
                    property real travel: 0

                    enabled: button.modelData.pinned === true && !taskbar.dragHeld
                    target: null
                    acceptedButtons: Qt.LeftButton
                    xAxis.enabled: !taskbar.vertical
                    yAxis.enabled: taskbar.vertical
                    cursorShape: Qt.ClosedHandCursor
                    onActiveTranslationChanged: {
                        if (!active)
                            return
                        travel = taskbar.vertical ? activeTranslation.y : activeTranslation.x
                        taskbar.dragTo = Math.max(0, Math.min(taskbar.pinnedCount - 1,
                            taskbar.dragFrom + Math.round(travel / taskbar.step)))
                    }
                    onActiveChanged: {
                        if (active) {
                            travel = 0
                            taskbar.animateSlide = true
                            taskbar.dragFrom = button.pinIndex
                            taskbar.dragTo = button.pinIndex
                            taskbar.dragId = button.modelData.id
                            return
                        }
                        if (taskbar.dragTo === taskbar.dragFrom || taskbar.dragFrom === -1) {
                            // Back where it started: let it glide home, then forget the drag
                            dragRelease.restart()
                            return
                        }
                        // Held in the gap until the bar shows the new order
                        taskbar.dragHeld = true
                        apps.move(button.modelData.id, taskbar.dragTo)
                        dragRelease.restart()
                    }
                }
                // Handlers rather than onClicked, which a right-click also sends
                TapHandler {
                    id: leftTap

                    acceptedButtons: Qt.LeftButton
                    onTapped: {
                        if (button.windows.length === 0)
                            taskbar.launch(button.modelData.id)
                        else
                            // The one in front, or else the last one opened
                            apps.activate((button.windows.find(window => window.active) ?? button.windows[button.windows.length - 1]).hwnd)
                    }
                }
                TapHandler {
                    acceptedButtons: Qt.MiddleButton
                    onTapped: taskbar.launch(button.modelData.id)
                }
                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: button.info = !button.info
                }
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }

                background: Rectangle {
                    radius: 8
                    color: button.flashing ? Qt.alpha(taskbar.activeColor, 0.35)
                        : button.hovered ? taskbar.hoverColor : "transparent"
                    scale: leftTap.pressed ? 0.85 : 1

                    Behavior on color {
                        enabled: taskbar.animationDuration > 0
                        ColorAnimation { duration: taskbar.animationDuration * 0.6; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                    }
                    Behavior on scale {
                        NumberAnimation { duration: 140; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                    }
                }

                contentItem: Item {
                    Image {
                        anchors.centerIn: parent
                        width: taskbar.iconSize
                        height: taskbar.iconSize
                        sourceSize: Qt.size(taskbar.iconSize, taskbar.iconSize)
                        source: taskbar.iconUrl(button.modelData.icon)
                        smooth: true
                        asynchronous: true
                        scale: leftTap.pressed ? 0.85 : 1

                        Behavior on scale {
                            NumberAnimation { duration: 140; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
                        }
                    }

                    // Toward the screen's edge: left of the icon on a left bar, above it on a top one
                    Rectangle {
                        readonly property string edge: taskbar.bar?.edge ?? "left"
                        readonly property int length: button.active ? 12 : 4

                        width: taskbar.vertical ? 4 : length
                        height: taskbar.vertical ? length : 4
                        radius: 2
                        x: edge === "left" ? -7 : edge === "right" ? parent.width + 3 : (parent.width - width) / 2
                        y: edge === "top" ? -7 : edge === "bottom" ? parent.height + 3 : (parent.height - height) / 2
                        color: button.active ? taskbar.activeColor : taskbar.dotColor
                        opacity: button.windows.length > 0 ? 1 : 0

                        Behavior on width {
                            NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                        }
                        Behavior on height {
                            NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
                        }
                        Behavior on opacity {
                            NumberAnimation { duration: 160 }
                        }
                    }
                }
            }
        }
    }
}
