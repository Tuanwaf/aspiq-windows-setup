pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"

// The time stacked for a vertical bar: hours, minutes and AM/PM. Its calendar shows in the bar's shared panel.
Item {
    id: clock

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // 24-hour time, or hours, minutes and AM/PM; follows Windows' short time format unless set here
    property bool use24Hour: ThemeSettings.use24Hour
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property color accentColor: theme.colors.accent
    property color textOnAccentColor: theme.colors.textOnAccent
    property string shortTimeFormat: Qt.locale().timeFormat(Locale.ShortFormat)
    property font timeFont
    timeFont.family: theme.bar.font.family
    timeFont.pixelSize: 13
    timeFont.weight: 600
    property font popupFont
    popupFont.family: theme.popup.font.family
    popupFont.pixelSize: 12

    property date now: new Date()
    property int shownMonth: now.getMonth()
    property int shownYear: now.getFullYear()

    function refresh() {
        now = new Date()
        tick.interval = 60000 - now.getSeconds() * 1000 - now.getMilliseconds()
        tick.restart()
    }

    function showMonth(offset: int) {
        const shown = new Date(shownYear, shownMonth + offset, 1)
        shownMonth = shown.getMonth()
        shownYear = shown.getFullYear()
    }

    property Component popout: Component {
        ColumnLayout {
            spacing: 8

            Component.onCompleted: {
                clock.shownMonth = clock.now.getMonth()
                clock.shownYear = clock.now.getFullYear()
            }

            Text {
                text: Qt.locale().standaloneDayName(clock.now.getDay())
                color: clock.secondaryColor
                font.family: clock.popupFont.family
                font.pixelSize: 12
            }

            Text {
                text: Qt.formatDate(clock.now, "MMMM d, yyyy")
                color: clock.textColor
                font.family: clock.popupFont.family
                font.pixelSize: 20
                font.weight: 600
            }

            RowLayout {
                Layout.topMargin: 6

                Text {
                    Layout.fillWidth: true
                    text: `${Qt.locale().standaloneMonthName(clock.shownMonth)} ${clock.shownYear}`
                    color: clock.textColor
                    font.family: clock.popupFont.family
                    font.pixelSize: 13
                    font.weight: 600
                }

                Repeater {
                    model: [{ glyph: "chevron_left", offset: -1 }, { glyph: "chevron_right", offset: 1 }]

                    delegate: Text {
                        id: step

                        required property var modelData

                        text: modelData.glyph
                        color: clock.secondaryColor
                        font.family: clock.theme.popup.iconFont.family
                        font.pixelSize: 12
                        leftPadding: 8
                        rightPadding: 8

                        TapHandler {
                            onTapped: clock.showMonth(step.modelData.offset)
                        }
                    }
                }
            }

            DayOfWeekRow {
                Layout.fillWidth: true

                delegate: Text {
                    required property string shortName

                    text: shortName
                    color: clock.tertiaryColor
                    font.family: clock.popupFont.family
                    font.pixelSize: 11
                    horizontalAlignment: Text.AlignHCenter
                }
            }

            MonthGrid {
                id: grid

                Layout.preferredWidth: 7 * 34
                Layout.preferredHeight: 6 * 30
                month: clock.shownMonth
                year: clock.shownYear
                Component.onCompleted: Holidays.load(year)
                onYearChanged: Holidays.load(year)

                delegate: Text {
                    id: day

                    required property var model
                    readonly property bool today: model.date.toDateString() === clock.now.toDateString()
                    readonly property bool holiday: Holidays.nameOn(model.date) !== ""

                    text: model.day
                    color: today ? clock.textOnAccentColor : model.month !== grid.month ? clock.tertiaryColor
                        : holiday ? clock.accentColor : clock.textColor
                    font.family: clock.popupFont.family
                    font.pixelSize: 12
                    font.weight: today || holiday ? 600 : 400
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter

                    Rectangle {
                        anchors.centerIn: parent
                        width: 26
                        height: 26
                        radius: 13
                        color: clock.accentColor
                        visible: day.today
                        z: -1
                    }
                    // A holiday's dot
                    Rectangle {
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 1
                        width: 4
                        height: 4
                        radius: 2
                        color: day.today ? clock.textOnAccentColor : clock.accentColor
                        visible: day.holiday && day.model.month === grid.month
                    }
                }
            }

            // This month's holidays, by day
            Repeater {
                model: Holidays.inMonth(clock.shownYear, clock.shownMonth)

                delegate: RowLayout {
                    id: holidayRow

                    required property var modelData

                    Layout.fillWidth: true
                    Layout.preferredWidth: 7 * 34
                    spacing: 8

                    Text {
                        Layout.preferredWidth: 20
                        horizontalAlignment: Text.AlignRight
                        text: holidayRow.modelData.day
                        color: clock.accentColor
                        font.family: clock.popupFont.family
                        font.pixelSize: 11
                        font.weight: 600
                    }
                    Text {
                        Layout.fillWidth: true
                        text: holidayRow.modelData.name
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: clock.secondaryColor
                        font.family: clock.popupFont.family
                        font.pixelSize: 11
                    }
                }
            }
        }
    }

    // The time sits in a pill like FrameStatus's icons, as wide as that pill
    property color pillColor: theme.colors.card
    property int pillWidth: 38
    property int pillPadding: 10

    implicitWidth: Math.max(pillWidth, time.implicitWidth + 8)
    implicitHeight: time.implicitHeight + 2 * pillPadding

    Component.onCompleted: refresh()

    // Centered at its own width: the bar can make the widget wider than the pill
    Rectangle {
        anchors.centerIn: parent
        width: Math.max(clock.pillWidth, time.implicitWidth + 8)
        height: parent.height
        radius: width / 2
        color: clock.pillColor
    }

    Timer {
        id: tick

        onTriggered: clock.refresh()
    }

    Column {
        id: time

        anchors.centerIn: parent

        Repeater {
            model: clock.use24Hour ? ["HH", "mm"] : ["hh AP", "mm", "AP"]

            delegate: Text {
                required property string modelData

                anchors.horizontalCenter: parent.horizontalCenter
                text: modelData === "hh AP" ? Qt.formatTime(clock.now, modelData).replace(/\s*(AM|PM)$/, "") : Qt.formatTime(clock.now, modelData)
                color: modelData === "AP" ? clock.secondaryColor : clock.textColor
                font.family: clock.timeFont.family
                font.pixelSize: modelData === "AP" ? 12 : clock.timeFont.pixelSize
                font.weight: clock.timeFont.weight
            }
        }
    }
}
