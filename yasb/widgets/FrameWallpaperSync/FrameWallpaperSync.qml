import QtQuick
import Yasb
import Yasb.Bar
import "../FrameWelcome"

// Keeps the theme in the wallpaper's colours, like Caelestia's dynamic scheme: wallpaper-watch.ps1 reports Windows'
// wallpaper (which Wallpaper Engine also sets, as a picture of what it shows) as soon as it changes, and this runs
// matugen/apply.ps1 then. The script runs matugen with the scheme and mode picked in the guide's settings (kept by ThemeSettings),
// which writes themes/matugen.qml and recolours tacky-borders.
// It takes no room on the bar.
Item {
    id: sync

    required property BarBase bar
    // On every screen's bar, but only the main screen's runs matugen
    readonly property bool primary: Qt.application.screens.length > 0 && Qt.application.screens[0].name === bar.screenName

    property string script: decodeURIComponent(Qt.resolvedUrl("../../matugen/apply.ps1").toString().replace("file:///", ""))

    property string wallpaper: ""

    implicitWidth: 0
    implicitHeight: 0

    // One process for as long as YASB runs, waiting on Windows' notice of a change: a line for each wallpaper
    Process {
        id: watch

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
            decodeURIComponent(Qt.resolvedUrl("wallpaper-watch.ps1").toString().replace("file:///", ""))]
        format: "lines"
        onReceived: value => {
            const path = String(value).trim()
            if (path !== "" && path !== sync.wallpaper) {
                sync.wallpaper = path
                generate.run()
            }
        }
        onFailed: console.warn("The wallpaper watch stopped:", error)
    }

    Component.onCompleted: {
        if (primary)
            watch.run()
    }

    Process {
        id: generate

        command: ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", sync.script,
            "-Scheme", ThemeSettings.scheme, "-Mode", ThemeSettings.schemeMode]
        onFailed: console.warn("matugen failed:", error)
    }
}
