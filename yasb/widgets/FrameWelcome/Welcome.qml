pragma Singleton

import QtCore
import QtQuick

// Lets the bar menu open the welcome guide, which lives in FrameWelcome on the main screen's top bar
QtObject {
    // "guide" for the whole guide, "settings" for its settings page, "changes" for the notes of each version
    signal openRequested(string page)
    // While the fonts install on the first start; the bars hide their widgets, which would show without icons
    property bool installingFonts: false
    // Set once the guide installed them: YASB sees fonts new to Windows only when it starts again, so until then it
    // loads them from where they went
    property bool fontsInstalled: false
    readonly property string fontsFolder: StandardPaths.writableLocation(StandardPaths.GenericDataLocation)
        + "/Microsoft/Windows/Fonts/"
    property FontLoader textFont: FontLoader {
        source: fontsInstalled ? fontsFolder + "Rubik-VariableFont_wght.ttf" : ""
    }
    property FontLoader iconFont: FontLoader {
        source: fontsInstalled ? fontsFolder + "MaterialSymbolsRounded.ttf" : ""
    }
}
