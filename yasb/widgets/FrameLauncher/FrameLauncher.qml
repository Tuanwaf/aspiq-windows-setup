pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import Yasb.Common
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"

// The launcher: a wide card floating in the middle of the screen, opened by Alt+Space or a click on the middle of the
// bottom bar. With nothing typed it lists the apps pinned to the taskbar, if any; typing searches with Quick Launch:
// apps, / files, = maths, > system commands, ? the web, and : the theme's own actions. Arrows pick a row, Enter runs it.
// The selected or hovered row shows buttons, like PowerToys Run's: open, run as administrator (Ctrl+Shift+Enter), open
// file location (Ctrl+Shift+E) and copy path (Ctrl+Shift+C). A right-click or the Menu key shows every action. Escape
// closes.
Item {
    id: launcher

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // Every screen's bar has it; the hotkey opens the one under the pointer. Set "" to open it only by clicking
    // Set in the welcome guide's settings
    property string hotkey: ThemeSettings.launcherHotkey
    // Length of the stretch in the middle of the bar that opens it, in pixels; whether resting there opens it too
    property int zoneLength: 300
    property bool openOnHover: ThemeSettings.launcherOnHover
    property int iconSize: 24
    // The theme's actions after ":", run through matugen/apply.ps1
    property string themeScript: decodeURIComponent(Qt.resolvedUrl("../../matugen/apply.ps1").toString().replace("file:///", ""))
    readonly property var schemes: [
        { id: "scheme-smart", name: "Smart" }, { id: "scheme-tonal-spot", name: "Tonal" },
        { id: "scheme-vibrant", name: "Vibrant" }, { id: "scheme-expressive", name: "Expressive" },
        { id: "scheme-fidelity", name: "Fidelity" }, { id: "scheme-monochrome", name: "Mono" }
    ]
    readonly property bool actionMode: field.text.startsWith(":")
    property int panelWidth: 760
    property int rowHeight: 44
    // Results shown before the list scrolls
    property int visibleRows: 6
    property int maxResults: 50
    // Each search provider as Quick Launch names it: on or off, its prefix ("*" for none), its order, its options.
    // Quick Launch turns on any provider left out, so every one is listed.
    property var providers: ({
        apps: { enabled: true, prefix: "*", priority: 0, show_recent: true, max_recent: 10, show_description: false },
        file_search: { enabled: true, prefix: "/", priority: 0, backend: "disk", show_path: true, show_preview: false },
        calculator: { enabled: true, prefix: "=", priority: 0 },
        system_commands: { enabled: true, prefix: ">", priority: 0 },
        web_search: { enabled: true, prefix: "?", priority: 0, engine: "google", custom_engines: [], remove_engines: [] },
        bookmarks: { enabled: false },
        clipboard_history: { enabled: false },
        color: { enabled: false },
        binance: { enabled: false },
        currency: { enabled: false },
        dev_tools: { enabled: false },
        emoji: { enabled: false },
        hacker_news: { enabled: false },
        ip_info: { enabled: false },
        kill_process: { enabled: false },
        port_viewer: { enabled: false },
        settings: { enabled: false },
        snippets: { enabled: false },
        ssh: { enabled: false },
        unit_converter: { enabled: false },
        window_switcher: { enabled: false },
        windows_terminal: { enabled: false },
        world_clock: { enabled: false },
        vscode: { enabled: false },
        github_notifications: { enabled: false },
        wsl: { enabled: false }
    })
    property string placeholder: qsTr("Search")
    // The card's corners and the space around its contents (fillet is unused since it floats)
    property real fillet: 18
    property real cornerRadius: 24
    property real padding: 16
    property int spatialDuration: 450
    property list<real> spatialCurve: [0.38, 1.21, 0.22, 1, 1, 1]
    property int fadeDuration: 220
    property color panelColor: theme.colors.background
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color placeholderColor: theme.colors.textTertiary
    property color selectedColor: theme.colors.control
    property color hoverColor: theme.colors.hover
    property color dividerColor: theme.colors.divider
    property color accentColor: theme.colors.accent
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    property font queryFont
    queryFont.family: theme.popup.font.family
    queryFont.pixelSize: 20
    property font resultFont
    resultFont.family: theme.popup.font.family
    resultFont.pixelSize: 14
    property font descriptionFont
    descriptionFont.family: theme.popup.font.family
    descriptionFont.pixelSize: 11

    // The bar hides widgets with no size, so the launcher takes the stretch that opens it; nothing is drawn there
    implicitWidth: bar.vertical ? bar.width : zoneLength
    implicitHeight: bar.vertical ? zoneLength : bar.height

    HoverHandler {
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: {
            if (hovered && launcher.openOnHover && !panel.visible)
                launcher.open()
        }
    }

    TapHandler {
        onTapped: launcher.toggle()
    }

    Process {
        id: applyTheme

        onFailed: console.warn("Changing the scheme failed:", error)
    }

    // The theme's actions matching what follows ":", as rows like Quick Launch's
    ListModel {
        id: actions
    }

    function listActions() {
        const query = field.text.slice(1).trim().toLowerCase()
        const all = ThemeSettings.schemes.map(s => ({ title: qsTr("%1 scheme").arg(s.name),
                description: s.id === ThemeSettings.scheme ? qsTr("Current colour scheme") : qsTr("Colours from the wallpaper"),
                iconText: "palette", scheme: s.id, mode: ThemeSettings.schemeMode }))
            .concat([
                { title: qsTr("Dark mode"), description: ThemeSettings.schemeMode === "dark" ? qsTr("Current mode") : "",
                    iconText: "dark_mode", scheme: ThemeSettings.scheme, mode: "dark" },
                { title: qsTr("Light mode"), description: ThemeSettings.schemeMode === "light" ? qsTr("Current mode") : "",
                    iconText: "light_mode", scheme: ThemeSettings.scheme, mode: "light" }
            ])
        actions.clear()
        for (const action of all.filter(a => a.title.toLowerCase().includes(query)))
            actions.append({ title: action.title, description: action.description, icon: "", iconText: action.iconText,
                separator: false, loading: false, path: "", scheme: action.scheme, mode: action.mode })
    }

    // With nothing typed, the apps pinned to the left bar's taskbar, in their order there; none pinned, none shown.
    // Typing searches as before
    readonly property bool homeMode: field.text === ""
    property var homeApps: []
    readonly property ListView currentList: homeMode ? homeList : list
    // Finds a pinned app's file, to show it in Explorer or copy its path
    readonly property string appPathScript: decodeURIComponent(Qt.resolvedUrl("app-path.ps1").toString().replace("file:///", ""))
    // The taskbar's pins, with icons made for them (pins.ps1). A second TaskbarApps here would hang YASB as it starts,
    // so the launcher reads the file the taskbar keeps them in, each time it opens
    readonly property string pinsScript: decodeURIComponent(Qt.resolvedUrl("pins.ps1").toString().replace("file:///", ""))

    Process {
        id: pinsReader

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", launcher.pinsScript]
        onFinished: {
            try {
                launcher.homeApps = JSON.parse(output.trim() || "[]").map(app => Object.assign(app, {
                    icon: app.icon ? "file:///" + app.icon : ""
                }))
            } catch (e) {
                console.warn("Reading the pinned apps failed:", e)
            }
        }
        onFailed: console.warn("Reading the pinned apps failed:", error)
    }

    Component.onCompleted: pinsReader.run()

    Process {
        id: starter

        // explorer.exe returns 1 even when it started the app
        onFailed: {
            if (!String(error).includes("code 1"))
                console.warn("Starting the app failed:", error)
        }
    }

    // From its Start menu shortcut when it has one, so it starts with the shortcut's arguments, as from Start;
    // otherwise its program or, for a packaged app, through the Apps folder
    function launchPinned(app: var, asAdmin: bool) {
        const target = app.shortcut || app.exe || (app.aumid ? "shell:AppsFolder\\" + app.aumid : "")
        if (!target)
            return
        starter.command = asAdmin
            ? ["powershell.exe", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command",
                `Start-Process -Verb RunAs -FilePath '${target.replace(/'/g, "''")}'`]
            : ["explorer.exe", target]
        starter.run()
    }

    // The buttons on a row, like PowerToys Run's: what can be done with it, with a glyph and the shortcut. A search
    // result's come from Quick Launch's right-click actions; the rest stay in the right-click menu
    readonly property var actionInfo: ({
        run: { glyph: "play_arrow", label: qsTr("Open"), keys: "Enter" },
        run_as_admin: { glyph: "shield_person", label: qsTr("Run as administrator"), keys: "Ctrl+Shift+Enter" },
        run_as_diff_user: { glyph: "group", label: qsTr("Run as different user"), keys: "" },
        open_file_location: { glyph: "folder_open", label: qsTr("Open file location"), keys: "Ctrl+Shift+E" },
        copy_path: { glyph: "content_copy", label: qsTr("Copy path"), keys: "Ctrl+Shift+C" }
    })

    function rowActions(home: bool, index: int): var {
        const make = id => Object.assign({ id: id }, actionInfo[id])
        if (home)
            return homeApps[index] ? ["run", "run_as_admin", "open_file_location", "copy_path"].map(make) : []
        if (actionMode)
            return [make("run")]
        const offered = (search.contextActions(index) ?? []).filter(a => a.enabled !== false).map(a => a.id)
        return ["run"].concat(["run_as_admin", "run_as_diff_user", "open_file_location", "copy_path"]
            .filter(id => offered.includes(id))).map(make)
    }

    function doAction(home: bool, index: int, id: string) {
        if (home) {
            const app = homeApps[index]
            if (!app)
                return
            if (id === "open_file_location" || id === "copy_path") {
                starter.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden",
                    "-ExecutionPolicy", "Bypass", "-File", appPathScript, "-Id", app.id,
                    "-Action", id === "copy_path" ? "copy" : "reveal"]
                starter.run()
            } else {
                launchPinned(app, id === "run_as_admin")
            }
            close()
            return
        }
        if (id === "run" || id === "run_as_admin") {
            run(index, id === "run_as_admin")
            return
        }
        search.runContextAction(index, id)
        close()
    }

    // A shortcut for one of the current row's buttons, when it has that button
    function shortcut(id: string): bool {
        const index = currentList.currentIndex
        if (!rowActions(homeMode, index).some(a => a.id === id))
            return false
        doAction(homeMode, index, id)
        return true
    }

    // Ctrl+Shift with Enter or a click runs an app as administrator, as in the Start menu
    function run(index: int, asAdmin: bool) {
        if (homeMode) {
            doAction(true, index, asAdmin ? "run_as_admin" : "run")
            return
        }
        if (!actionMode && asAdmin) {
            // Only apps offer it, from Quick Launch's right-click actions; anything else just runs
            const admin = search.contextActions(index).find(a => a.id === "run_as_admin" && a.enabled !== false)
            if (admin) {
                search.runContextAction(index, admin.id)
                close()
                return
            }
        }
        if (!actionMode) {
            search.execute(index)
            return
        }
        const action = actions.get(index)
        if (!action)
            return
        ThemeSettings.set("scheme", action.scheme)
        ThemeSettings.set("schemeMode", action.mode)
        applyTheme.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
            "-File", themeScript, "-Scheme", action.scheme, "-Mode", action.mode]
        applyTheme.run()
        close()
    }

    // A row's right-click menu, beside it: a pinned app's buttons, or everything Quick Launch offers for a search
    // result; the theme's own ":" actions have none
    function showMenu(home: bool, index: int, item: Item) {
        if ((!home && actionMode) || index < 0 || !item)
            return
        const items = home ? rowActions(true, index).map(a => ({ id: a.id, label: a.label, enabled: true }))
            : search.contextActions(index)
        if (!items.length)
            return
        currentList.currentIndex = index
        resultMenu.home = home
        resultMenu.row = index
        resultMenu.actions = items
        resultMenu.popup(item, item.width - 220 - 8, item.height)
    }

    function toggle() {
        if (panel.visible && !exit.running)
            close()
        else
            open()
    }

    function open() {
        exit.stop()
        panel.framesUntilHidden = 0
        field.text = ""
        search.search("")
        list.currentIndex = 0
        homeList.currentIndex = 0
        // Pins may have changed since last time
        pinsReader.run()
        panel.place()
        panel.show()
        panel.raise()
        search.activate(panel)
        field.forceActiveFocus()
        enter.restart()
    }

    function close() {
        if (!panel.visible || exit.running)
            return
        enter.stop()
        exit.restart()
    }

    function select(step: int) {
        const view = currentList
        let row = view.currentIndex
        for (let i = 0; i < view.count; i++) {
            row = Math.max(0, Math.min(view.count - 1, row + step))
            if (!(view.itemAtIndex(row) as ResultRow)?.separator)
                break
        }
        view.currentIndex = row
    }

    // One line per result: its icon and name, and on the selected or hovered row its buttons, like PowerToys Run's
    component ResultRow: Rectangle {
        id: row

        required property int index
        required property string title
        required property string description
        required property string icon
        required property string iconText
        required property bool separator
        required property bool loading
        // A pinned app rather than a search result
        property bool home: false
        readonly property bool current: ListView.isCurrentItem
        readonly property bool showActions: !separator && !loading && (current || rowHover.hovered)
        // Asked for only while they show, since a search result's come from its provider
        readonly property var rowActions: showActions ? launcher.rowActions(home, index) : []

        width: ListView.view.width
        height: separator ? 9 : launcher.rowHeight
        radius: 10
        color: !separator && current ? launcher.selectedColor
            : rowHover.hovered && !separator ? launcher.hoverColor : "transparent"

        Behavior on color {
            ColorAnimation { duration: 100 }
        }

        // The app's icon, or a glyph: an emoji from Quick Launch, a Material Symbols name for the theme's actions
        Item {
            id: iconBox

            visible: !row.separator && (row.icon !== "" || row.iconText !== "")
            anchors.left: parent.left
            anchors.leftMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            width: launcher.iconSize
            height: launcher.iconSize

            Image {
                anchors.fill: parent
                visible: row.icon !== ""
                source: row.icon
                sourceSize: Qt.size(launcher.iconSize * 2, launcher.iconSize * 2)
                fillMode: Image.PreserveAspectFit
                asynchronous: true
            }

            Text {
                anchors.centerIn: parent
                visible: row.icon === ""
                text: row.iconText
                color: launcher.secondaryColor
                font.family: launcher.actionMode ? launcher.iconFont.family : launcher.resultFont.family
                font.pixelSize: launcher.iconSize * 0.8
            }
        }

        Rectangle {
            visible: row.separator
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            height: 1
            color: launcher.dividerColor
        }

        Text {
            visible: !row.separator
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: iconBox.visible ? iconBox.right : parent.left
            anchors.right: buttons.visible ? buttons.left : parent.right
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            text: row.loading ? qsTr("Searching…") : row.title
            elide: Text.ElideRight
            color: row.loading ? launcher.secondaryColor : launcher.textColor
            font.family: launcher.resultFont.family
            font.pixelSize: launcher.resultFont.pixelSize
        }

        HoverHandler {
            id: rowHover
        }

        TapHandler {
            enabled: !row.separator
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onTapped: (eventPoint, button) => {
                if (button === Qt.RightButton) {
                    launcher.showMenu(row.home, row.index, row)
                    return
                }
                row.ListView.view.currentIndex = row.index
                launcher.run(row.index, !!(point.modifiers & Qt.ControlModifier) && !!(point.modifiers & Qt.ShiftModifier))
            }
        }

        Row {
            id: buttons

            visible: row.rowActions.length > 0
            anchors.right: parent.right
            anchors.rightMargin: 6
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2

            Repeater {
                model: row.rowActions

                delegate: Rectangle {
                    id: button

                    required property var modelData

                    width: 32
                    height: 32
                    radius: 8
                    color: buttonArea.containsMouse ? launcher.hoverColor : "transparent"

                    Text {
                        anchors.centerIn: parent
                        text: button.modelData.glyph
                        color: buttonArea.containsMouse ? launcher.textColor : launcher.secondaryColor
                        font.family: launcher.iconFont.family
                        font.pixelSize: 18
                    }

                    MouseArea {
                        id: buttonArea

                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: launcher.doAction(row.home, row.index, button.modelData.id)
                    }

                    ToolTip.visible: buttonArea.containsMouse
                    ToolTip.delay: 400
                    ToolTip.text: button.modelData.keys ? `${button.modelData.label}  (${button.modelData.keys})`
                        : button.modelData.label
                }
            }
        }
    }

    Hotkey {
        keys: launcher.hotkey
        screen: "cursor"
        onActivated: launcher.toggle()
    }

    QuickLaunchSearch {
        id: search

        maxResults: launcher.maxResults
        providers: launcher.providers
        onCloseRequested: launcher.close()
        onQueryRequested: text => {
            field.text = text
            search.search(text)
        }
    }

    PopupWindow {
        id: panel

        property real reveal: 0
        property real contentsShown: 0
        property int framesUntilHidden: 0
        // The search bar, and the space around the list under it
        readonly property real fieldHeight: 60
        readonly property real listPadding: 8
        // The "Recommended" heading over the pinned apps
        readonly property real headingHeight: 30
        // From the number of rows, since a list with no height creates no rows to measure
        readonly property int rows: launcher.homeMode ? launcher.homeApps.length : list.count
        readonly property real listHeight: Math.min(rows, launcher.visibleRows) * launcher.rowHeight
            + (launcher.homeMode && rows > 0 ? headingHeight : 0)
        readonly property real targetDepth: fieldHeight + (rows > 0 ? 1 + listHeight + 2 * listPadding : 0)
        property real depth: targetDepth
        readonly property real length: launcher.panelWidth
        // Room around the card for its shadow
        readonly property real margin: 40
        // The deepest the card gets, with every row showing
        readonly property real maxDepth: fieldHeight + 1 + launcher.visibleRows * launcher.rowHeight + headingHeight
            + 2 * listPadding
        // It scales up a little as it fades in, with a slight overshoot from the spatial curve, and back as it goes
        readonly property real cardScale: 0.94 + 0.06 * reveal
        readonly property real cardOpacity: Math.max(0, Math.min(1, reveal))

        Behavior on depth {
            enabled: panel.visible
            NumberAnimation { duration: launcher.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: launcher.spatialCurve }
        }

        // Floating in the middle of the bar's screen: the card at its deepest is centred, and fewer results shorten it
        // from the bottom, so the search field stays put
        function place() {
            const origin = launcher.bar.mapToGlobal(launcher.bar.width / 2, launcher.bar.height / 2)
            const screens = Qt.application.screens
            const screen = screens.find(s => origin.x >= s.virtualX && origin.x < s.virtualX + s.width
                && origin.y >= s.virtualY && origin.y < s.virtualY + s.height) ?? screens[0]
            width = Math.ceil(length + 2 * margin)
            height = Math.ceil(maxDepth * 1.1 + 2 * margin)
            x = Math.round(screen.virtualX + (screen.width - width) / 2)
            y = Math.round(screen.virtualY + (screen.height - maxDepth) / 2 - margin)
        }

        function finishHiding() {
            hide()
            reveal = 0
            contentsShown = 0
            search.deactivate()
        }

        onActiveChanged: {
            if (!active && visible)
                launcher.close()
        }
        onAfterAnimating: {
            if (framesUntilHidden === 0)
                return
            if (--framesUntilHidden === 0)
                finishHiding()
            else
                update()
        }

        transientParent: null
        flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.NoDropShadowWindowHint
        color: "transparent"
        title: "Frame Launcher"

        ParallelAnimation {
            id: enter

            NumberAnimation { target: panel; property: "reveal"; to: 1; duration: launcher.spatialDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: launcher.spatialCurve }
            NumberAnimation { target: panel; property: "contentsShown"; to: 1; duration: launcher.fadeDuration; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.2, 0, 0, 1, 1, 1] }
        }

        ParallelAnimation {
            id: exit

            // Starts going at once and eases out, so it never seems to hang after Escape
            NumberAnimation { target: panel; property: "reveal"; to: 0; duration: 200; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.05, 0.7, 0.1, 1, 1, 1] }
            NumberAnimation { target: panel; property: "contentsShown"; to: 0; duration: 140; easing.type: Easing.BezierSpline; easing.bezierCurve: [0.05, 0.7, 0.1, 1, 1, 1] }
            onFinished: {
                panel.framesUntilHidden = 2
                panel.update()
            }
        }

        // A press beside the panel closes it
        MouseArea {
            anchors.fill: parent
            onPressed: mouse => {
                if (!body.contains(mapToItem(body, mouse.x, mouse.y)))
                    launcher.close()
            }
        }

        // The card, with a soft shadow like the other panels'
        Rectangle {
            x: body.x
            y: body.y
            width: body.width
            height: body.height
            radius: launcher.cornerRadius
            color: launcher.panelColor
            border.color: launcher.dividerColor
            border.width: 1
            opacity: panel.cardOpacity
            transform: Scale {
                origin.x: body.width / 2
                xScale: panel.cardScale
                yScale: panel.cardScale
            }
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: "#000000"
                shadowOpacity: 0.5
                shadowBlur: 0.9
                blurMax: 32
            }
        }

        // The card's contents, from its top: a change in the number of results moves only its bottom edge
        Item {
            id: body

            x: panel.margin
            y: panel.margin
            width: panel.length
            height: panel.depth
            clip: true
            opacity: panel.cardOpacity
            transform: Scale {
                origin.x: body.width / 2
                xScale: panel.cardScale
                yScale: panel.cardScale
            }

            Column {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                opacity: panel.contentsShown

                // A plain search bar: a glyph and the text, nothing else
                TextField {
                    id: field

                    width: parent.width
                    height: panel.fieldHeight
                    verticalAlignment: TextInput.AlignVCenter
                    placeholderText: launcher.placeholder
                    placeholderTextColor: launcher.placeholderColor
                    color: launcher.textColor
                    font: launcher.queryFont
                    leftPadding: 56
                    rightPadding: 20
                    background: Item {
                        Text {
                            anchors.left: parent.left
                            anchors.leftMargin: 20
                            anchors.verticalCenter: parent.verticalCenter
                            text: launcher.actionMode ? "palette" : "search"
                            color: launcher.secondaryColor
                            font.family: launcher.iconFont.family
                            font.pixelSize: 22
                        }
                    }
                    // The text itself: actionMode's binding may not have caught up yet
                    onTextEdited: {
                        if (text.startsWith(":"))
                            launcher.listActions()
                        else if (text !== "")
                            search.search(text)
                        list.currentIndex = 0
                        homeList.currentIndex = 0
                    }
                    Keys.onPressed: event => {
                        const ctrlShift = !!(event.modifiers & Qt.ControlModifier) && !!(event.modifiers & Qt.ShiftModifier)
                        const view = launcher.currentList
                        if (event.key === Qt.Key_Down || event.key === Qt.Key_Up)
                            launcher.select(event.key === Qt.Key_Down ? 1 : -1)
                        else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                            launcher.run(view.currentIndex, ctrlShift)
                        else if (event.key === Qt.Key_Escape)
                            launcher.close()
                        else if (ctrlShift && event.key === Qt.Key_E)
                            launcher.shortcut("open_file_location")
                        else if (ctrlShift && event.key === Qt.Key_C)
                            launcher.shortcut("copy_path")
                        else if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && event.modifiers & Qt.ShiftModifier))
                            launcher.showMenu(launcher.homeMode, view.currentIndex, view.itemAtIndex(view.currentIndex))
                        else
                            return
                        event.accepted = true
                    }
                }

                Rectangle {
                    width: parent.width
                    height: 1
                    visible: panel.rows > 0
                    color: launcher.dividerColor
                }

                // A row's right-click menu: a pinned app's buttons, or Quick Launch's own actions for a result,
                // such as running an app as administrator or opening the file's location
                Menu {
                    id: resultMenu

                    property bool home: false
                    property int row: -1
                    property var actions: []

                    popupType: Popup.Item
                    enter: Transition {
                        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 120; easing.type: Easing.OutCubic }
                    }
                    topInset: 0
                    leftInset: 0
                    rightInset: 0
                    bottomInset: 0
                    font: launcher.resultFont
                    palette.active.text: launcher.textColor
                    palette.inactive.text: launcher.textColor
                    // Back to typing once it closes
                    onClosed: field.forceActiveFocus()

                    background: Rectangle {
                        implicitWidth: 220
                        radius: launcher.theme.menu.radius
                        color: launcher.theme.menu.background
                        border.color: launcher.theme.menu.border
                    }

                    Instantiator {
                        model: resultMenu.actions

                        delegate: MenuItem {
                            required property var modelData

                            text: modelData.label
                            enabled: modelData.enabled !== false
                            onTriggered: {
                                if (resultMenu.home) {
                                    launcher.doAction(true, resultMenu.row, modelData.id)
                                    return
                                }
                                search.runContextAction(resultMenu.row, modelData.id)
                                launcher.close()
                            }
                        }

                        onObjectAdded: (index, object) => resultMenu.insertItem(index, object)
                        onObjectRemoved: (index, object) => resultMenu.removeItem(object)
                    }
                }

                Item {
                    width: parent.width
                    height: panel.listHeight + 2 * panel.listPadding
                    visible: panel.rows > 0

                    // With nothing typed: the pinned apps
                    ListView {
                        id: homeList

                        x: panel.listPadding
                        y: panel.listPadding
                        width: parent.width - 2 * panel.listPadding
                        height: panel.listHeight
                        visible: launcher.homeMode
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: launcher.homeApps
                        header: Text {
                            width: ListView.view.width
                            height: panel.headingHeight
                            leftPadding: 12
                            verticalAlignment: Text.AlignVCenter
                            text: qsTr("Recommended")
                            color: launcher.secondaryColor
                            font.family: launcher.descriptionFont.family
                            font.pixelSize: 12
                            font.weight: Font.Medium
                        }
                        delegate: ResultRow {
                            required property var modelData

                            home: true
                            title: modelData.name
                            description: ""
                            icon: modelData.icon
                            iconText: ""
                            separator: false
                            loading: false
                        }
                        ScrollBar.vertical: ScrollBar {}
                    }

                    // Search results, or the theme's ":" actions
                    ListView {
                        id: list

                        x: panel.listPadding
                        y: panel.listPadding
                        width: parent.width - 2 * panel.listPadding
                        height: panel.listHeight
                        visible: !launcher.homeMode
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        model: launcher.actionMode ? actions : search.results
                        delegate: ResultRow {}
                        // Shows while the list scrolls or the pointer is on it
                        ScrollBar.vertical: ScrollBar {}
                    }
                }
            }
        }
    }
}
