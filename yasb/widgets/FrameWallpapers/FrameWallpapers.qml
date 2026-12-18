pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Shapes
import Yasb.Common
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"

// Your wallpapers as a grid in a panel that grows down out of a top bar, opened with a hotkey on the screen under the
// pointer: pictures from folders, or a Wallpaper Engine playlist. Picking one sets it on that screen;
// FrameWallpaperSync then recolours the theme from Windows' wallpaper. The first card picks one at random, the current
// one is marked. It takes no room on the bar. Click a card, or use the arrows and Enter; Escape or the hotkey closes it.
Item {
    id: wallpapers

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // Set in the welcome guide's settings
    property string hotkey: ThemeSettings.wallpapersHotkey
    // Where the wallpapers come from: "folders" (pictures), "wallpaperengine", or "auto" for Wallpaper Engine when it
    // is installed and folders otherwise
    property string source: ThemeSettings.wallpaperSource
    // folders: the folders to show; none means your Pictures folder. The guide's settings pick one
    property list<string> folders: ThemeSettings.wallpaperFolder !== "" ? [ThemeSettings.wallpaperFolder] : []
    // folders: transition before a wallpaper is set: circle, slide_top, diamond, split or "" for none
    property string animation: "circle"
    // wallpaperengine: where it is installed, and the playlist to show (every wallpaper until it exists)
    property string engine: "C:/Program Files (x86)/Steam/steamapps/common/wallpaper_engine"
    property string playlist: "YASB"
    property string listScript: decodeURIComponent(Qt.resolvedUrl("wallpaper-engine.ps1").toString().replace("file:///", ""))
    // Wallpaper Engine numbers monitors in Windows' order, which is the order Qt lists the screens in
    readonly property int monitor: {
        const screens = Qt.application.screens;
        for (let i = 0; i < screens.length; i++)
            if (screens[i].name === screenName)
                return i;
        return 0;
    }
    // Whether Wallpaper Engine listed any wallpapers
    property bool engineFound: false
    readonly property bool engineMode: source === "wallpaperengine" || (source === "auto" && engineFound)

    Component.onCompleted: if (source !== "folders") listing.run()
    // [{ title, preview, project, folder }] for both sources, and for Wallpaper Engine the folder of what each monitor
    // shows ({ Monitor0: folder })
    property var engineItems: []
    readonly property var items: engineMode ? engineItems
        : library.images.map(image => ({ title: image.name, preview: image.path, folder: image.path }))
    property var selected: ({})
    property int columns: 3
    property int cardWidth: 200
    property int cardHeight: 112
    property int cardRadius: 10
    property int cardSpacing: 12
    // Rows shown before the grid scrolls
    property real visibleRows: 3.6
    // The curves where the panel meets the bar, its bottom corners and the space around its contents
    property real fillet: 18
    property real cornerRadius: 24
    property real padding: 16
    property int spatialDuration: 450
    property list<real> spatialCurve: [0.38, 1.21, 0.22, 1, 1, 1]
    property int fadeDuration: 220
    property color panelColor: bar.color
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color placeholderColor: theme.colors.backgroundSecondary
    property color selectedColor: theme.colors.accent
    property color hoverColor: theme.colors.hover
    property font nameFont
    nameFont.family: theme.popup.font.family
    nameFont.pixelSize: 12
    property font iconFont
    iconFont.family: theme.popup.iconFont.family

    readonly property int cellWidth: cardWidth + cardSpacing
    readonly property int cellHeight: cardHeight + 30 + cardSpacing
    readonly property string screenName: bar.screenName
    property int current: -1

    implicitWidth: 0
    implicitHeight: 0

    function toggle() {
        if (panel.visible && !exit.running)
            close();
        else
            open();
    }

    function open() {
        exit.stop();
        panel.framesUntilHidden = 0;
        if (source !== "folders")
            listing.run();
        if (!engineMode)
            library.refresh();
        panel.place();
        panel.show();
        panel.raise();
        panel.requestActivate();
        grid.forceActiveFocus();
        enter.restart();
    }

    function close() {
        if (!panel.visible || exit.running)
            return;
        enter.stop();
        exit.restart();
    }

    // Card 0 is the random pick, the wallpapers follow it
    function pick(index: int) {
        if (items.length === 0)
            return;
        if (!engineMode) {
            if (index === 0)
                library.setRandomWallpaper();
            else
                library.setWallpaper(items[index - 1].preview);
            close();
            return;
        }
        const choice = index === 0 ? Math.floor(Math.random() * items.length) : index - 1;
        apply.command = [engine + "/wallpaper64.exe", "-control", "openWallpaper", "-file", items[choice].project,
            "-monitor", String(monitor)];
        apply.run();
        // Windows' wallpaper, which the theme follows, is the primary monitor's
        if (monitor === 0) {
            recolour.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                "-File", themeScript, "-Image", items[choice].preview, "-Scheme", ThemeSettings.scheme, "-Mode", ThemeSettings.schemeMode];
            recolour.run();
        }
        selected = Object.assign({}, selected, { ["Monitor" + monitor]: items[choice].folder });
        readCurrent();
        close();
    }

    function readCurrent() {
        if (engineMode) {
            const folder = selected["Monitor" + monitor] ?? "";
            current = items.findIndex(item => item.folder === folder);
        } else {
            current = library.currentIndex(screenName);
        }
        grid.currentIndex = current >= 0 ? current + 1 : 0;
        grid.positionViewAtIndex(grid.currentIndex, GridView.Contain);
    }

    // Every screen's bar has the picker; the hotkey opens the one under the pointer
    Hotkey {
        keys: wallpapers.hotkey
        screen: "cursor"
        onActivated: wallpapers.toggle()
    }

    WallpaperLibrary {
        id: library

        folders: wallpapers.folders
        transition: wallpapers.animation
        onImagesChanged: if (!wallpapers.engineMode) wallpapers.readCurrent()
        onCurrentChanged: if (!wallpapers.engineMode) wallpapers.readCurrent()
    }

    // Lists the wallpapers and what each monitor shows, each time the panel opens
    Process {
        id: listing

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
            wallpapers.listScript, "-Engine", wallpapers.engine, "-Playlist", wallpapers.playlist]
        onFinished: {
            try {
                const result = JSON.parse(String(output).replace(/^﻿/, ""));
                wallpapers.engineItems = result.items ?? [];
                wallpapers.engineFound = wallpapers.engineItems.length > 0;
                wallpapers.selected = result.selected ?? {};
                wallpapers.readCurrent();
            } catch (error) {
                console.warn("Reading Wallpaper Engine's wallpapers failed:", error);
            }
        }
        onFailed: console.warn("Listing Wallpaper Engine's wallpapers failed:", error)
    }

    Process {
        id: apply

        onFailed: console.warn("Setting the wallpaper failed:", error)
    }

    // Recolours the theme from the picked wallpaper's preview right away
    property string themeScript: decodeURIComponent(Qt.resolvedUrl("../../matugen/apply.ps1").toString().replace("file:///", ""))

    Process {
        id: recolour

        onFailed: console.warn("Recolouring from the preview failed:", error)
    }

    component Card: Item {
        id: card

        required property int index
        readonly property bool random: index === 0
        readonly property var image: random ? null : wallpapers.items[index - 1]
        readonly property bool isCurrent: index - 1 === wallpapers.current && !random
        readonly property bool highlighted: GridView.isCurrentItem || cardHover.hovered

        width: wallpapers.cellWidth
        height: wallpapers.cellHeight

        Item {
            id: frame

            x: wallpapers.cardSpacing / 2
            y: wallpapers.cardSpacing / 2
            width: wallpapers.cardWidth
            height: wallpapers.cardHeight

            Rectangle {
                anchors.fill: parent
                radius: wallpapers.cardRadius
                color: wallpapers.placeholderColor
            }

            // Wallpaper Engine's preview; an animated one shows its first frame
            Image {
                id: picture

                readonly property string preview: card.random ? (wallpapers.items[0]?.preview ?? "")
                    : (card.image?.preview ?? "")

                anchors.fill: parent
                visible: false
                source: preview ? "file:///" + preview : ""
                sourceSize: Qt.size(Math.round(frame.width * Screen.devicePixelRatio), Math.round(frame.height * Screen.devicePixelRatio))
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
            }

            Rectangle {
                id: mask

                anchors.fill: parent
                radius: wallpapers.cardRadius
                visible: false
                layer.enabled: true
            }

            MultiEffect {
                anchors.fill: parent
                source: picture
                visible: picture.status === Image.Ready
                maskEnabled: true
                maskSource: mask
                saturation: card.random ? -0.6 : 0
                brightness: card.random ? -0.25 : 0
            }

            Text {
                visible: card.random
                anchors.centerIn: parent
                text: "shuffle"
                color: "#ffffff"
                font.family: wallpapers.iconFont.family
                font.pixelSize: 26
            }

            Rectangle {
                anchors.fill: parent
                radius: wallpapers.cardRadius
                color: "transparent"
                border.width: card.isCurrent ? 2 : card.highlighted ? 2 : 0
                border.color: card.isCurrent ? wallpapers.selectedColor : wallpapers.theme.colors.border
            }

            Rectangle {
                visible: card.isCurrent
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 8
                width: 20
                height: 20
                radius: 10
                color: wallpapers.selectedColor

                Text {
                    anchors.centerIn: parent
                    text: "check"
                    color: wallpapers.theme.colors.textOnAccent
                    font.family: wallpapers.iconFont.family
                    font.pixelSize: 11
                }
            }
        }

        Text {
            anchors.left: frame.left
            anchors.right: frame.right
            anchors.top: frame.bottom
            anchors.topMargin: 6
            text: card.random ? qsTr("Random") : (card.image?.title ?? "")
            elide: Text.ElideRight
            color: card.isCurrent || card.random ? wallpapers.textColor : wallpapers.secondaryColor
            font.family: wallpapers.nameFont.family
            font.pixelSize: wallpapers.nameFont.pixelSize
            font.weight: card.isCurrent || card.random ? 600 : 400
        }

        HoverHandler {
            id: cardHover

            cursorShape: Qt.PointingHandCursor
        }

        TapHandler {
            onTapped: {
                card.GridView.view.currentIndex = card.index;
                wallpapers.pick(card.index);
            }
        }
    }

    PopupWindow {
        id: panel

        property real reveal: 0
        property real contentsShown: 0
        property int framesUntilHidden: 0
        readonly property real gridHeight: Math.round(wallpapers.visibleRows * wallpapers.cellHeight)
        readonly property real targetDepth: gridHeight + 2 * wallpapers.padding
        readonly property real shownDepth: Math.max(0, targetDepth * reveal)
        readonly property real start: wallpapers.fillet
        readonly property real length: wallpapers.columns * wallpapers.cellWidth + 2 * wallpapers.padding

        // Centered on the screen, hanging from the bar, tall enough for the panel's overshoot
        function place() {
            const origin = wallpapers.bar.mapToGlobal(0, 0);
            width = length + 2 * wallpapers.fillet;
            height = Math.ceil(targetDepth * 1.15);
            x = Math.round(origin.x + (wallpapers.bar.width - width) / 2);
            y = Math.round(origin.y + wallpapers.bar.height);
        }

        function point(along: real, across: real): string {
            return `${along} ${across}`;
        }

        function arc(radius: real, sweep: int, along: real, across: real): string {
            return `A ${radius} ${radius} 0 0 ${1 - sweep} ${point(along, across)}`;
        }

        // The panel with a curve into the bar at each end; a shallow panel is a rounded mound hanging from the bar
        function outline(): string {
            const d = shownDepth, s = start, l = length;
            if (d <= 0 || l <= 0)
                return "";
            const f = wallpapers.fillet;
            const c = Math.min(wallpapers.cornerRadius, l / 2);
            const reach = f + c;
            const run = d >= reach ? reach : Math.sqrt(reach * reach - (reach - d) * (reach - d));
            const meetAlong = run * f / reach;
            const meetAcross = f + (d - c - f) * f / reach;
            const first = s + c, last = s + l - c;
            const path = [`M ${point(first - run, 0)}`];
            if (d >= reach)
                path.push(arc(f, 0, s, f), `L ${point(s, d - c)}`);
            else
                path.push(arc(f, 0, first - run + meetAlong, meetAcross));
            path.push(arc(c, 1, first, d), `L ${point(last, d)}`);
            if (d >= reach)
                path.push(arc(c, 1, s + l, d - c), `L ${point(s + l, f)}`);
            else
                path.push(arc(c, 1, last + run - meetAlong, meetAcross));
            path.push(arc(f, 0, last + run, 0), "Z");
            return path.join(" ");
        }

        onActiveChanged: {
            if (!active && visible)
                wallpapers.close();
        }
        onAfterAnimating: {
            if (framesUntilHidden === 0)
                return;
            if (--framesUntilHidden === 0) {
                hide();
                reveal = 0;
                contentsShown = 0;
            } else {
                update();
            }
        }

        transientParent: null
        flags: Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.NoDropShadowWindowHint
        color: "transparent"
        title: "Frame Wallpapers"

        ParallelAnimation {
            id: enter

            NumberAnimation {
                target: panel
                property: "reveal"
                to: 1
                duration: wallpapers.spatialDuration
                easing.type: Easing.BezierSpline
                easing.bezierCurve: wallpapers.spatialCurve
            }
            NumberAnimation {
                target: panel
                property: "contentsShown"
                to: 1
                duration: wallpapers.fadeDuration
                easing.type: Easing.OutCubic
            }
        }

        ParallelAnimation {
            id: exit

            NumberAnimation {
                target: panel
                property: "reveal"
                to: 0
                duration: wallpapers.spatialDuration * 0.7
                easing.type: Easing.InCubic
            }
            NumberAnimation {
                target: panel
                property: "contentsShown"
                to: 0
                duration: wallpapers.fadeDuration * 0.7
                easing.type: Easing.InCubic
            }
            onFinished: {
                panel.framesUntilHidden = 2;
                panel.update();
            }
        }

        // A press beside the panel closes it
        MouseArea {
            anchors.fill: parent
            onPressed: mouse => {
                if (!body.contains(mapToItem(body, mouse.x, mouse.y)))
                    wallpapers.close();
            }
        }

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                fillColor: wallpapers.panelColor
                strokeWidth: -1

                PathSvg {
                    path: panel.outline()
                }
            }
        }

        // The panel's body; the grid sits at its bottom, so it comes down out of the bar with it
        Item {
            id: body

            x: panel.start
            width: panel.length
            height: panel.shownDepth
            clip: true

            GridView {
                id: grid

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.margins: wallpapers.padding
                height: panel.gridHeight
                opacity: panel.contentsShown
                clip: true
                cellWidth: wallpapers.cellWidth
                cellHeight: wallpapers.cellHeight
                boundsBehavior: Flickable.StopAtBounds
                keyNavigationEnabled: true
                model: wallpapers.items.length + 1
                delegate: Card {}
                ScrollBar.vertical: ScrollBar {}

                Keys.onPressed: event => {
                    if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                        wallpapers.pick(currentIndex);
                    else if (event.key === Qt.Key_Escape)
                        wallpapers.close();
                    else
                        return;
                    event.accepted = true;
                }
            }
        }
    }
}
