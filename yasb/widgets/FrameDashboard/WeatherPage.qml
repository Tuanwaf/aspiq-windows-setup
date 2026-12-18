pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Shapes
import Yasb.Common
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../../layouts"
import "../FrameWelcome"

// Customised, compact weather tab: now, with three details in pills, over the next days in one slim row
ColumnLayout {
    id: weatherTab

    // FrameDashboard, which holds the settings and services this page reads
    required property var dashboard
    readonly property var forecast: dashboard.services.forecast

    component Card: Rectangle {
        color: weatherTab.dashboard.cardColor
        radius: weatherTab.dashboard.cardRadius
    }

    component Label: Text {
        color: weatherTab.dashboard.textColor
        font.family: weatherTab.dashboard.font.family
        font.pixelSize: weatherTab.dashboard.font.pixelSize
        textFormat: Text.PlainText
        elide: Text.ElideRight
    }

    spacing: dashboard.spacing

    // Now
    Card {
        Layout.fillWidth: true
        // The panel takes its width from the tab's: keep it as wide as the other tabs
        implicitWidth: Math.max(820, nowRow.implicitWidth + 36)
        implicitHeight: nowRow.implicitHeight + 36

        RowLayout {
            id: nowRow

            anchors.fill: parent
            anchors.margins: 18
            spacing: 18

            Image {
                Layout.alignment: Qt.AlignVCenter
                Layout.preferredWidth: 84
                Layout.preferredHeight: 84
                source: dashboard.picture(forecast.condition)
                sourceSize: Qt.size(84, 84)
            }

            ColumnLayout {
                Layout.alignment: Qt.AlignVCenter
                spacing: 0

                Label {
                    text: forecast.ready ? forecast.values.temp : "--"
                    font.pixelSize: 46
                    font.weight: 700
                }
                Label {
                    Layout.maximumWidth: 220
                    text: forecast.values?.condition_text ?? qsTr("No weather")
                    font.pixelSize: 14
                    font.weight: 600
                }
                Label {
                    Layout.maximumWidth: 220
                    visible: forecast.ready
                    text: qsTr("Feels %1 · H %2 · L %3").arg(forecast.values?.feelslike ?? "")
                        .arg(forecast.values?.max_temp ?? "").arg(forecast.values?.min_temp ?? "")
                    color: dashboard.tertiaryColor
                    font.pixelSize: 12
                }
            }

            Item {
                Layout.fillWidth: true
            }

            // The place, which can be changed here, over three details in pills
            ColumnLayout {
                Layout.alignment: Qt.AlignVCenter
                spacing: 10

                RowLayout {
                    Layout.alignment: Qt.AlignRight
                    visible: !placeField.visible
                    spacing: 4

                    Text {
                        text: "location_on"
                        color: dashboard.accentColor
                        font.family: dashboard.iconFont.family
                        font.pixelSize: 15
                    }
                    Label {
                        Layout.maximumWidth: 240
                        text: forecast.values?.location ?? qsTr("Choose a place")
                        color: dashboard.secondaryColor
                        font.weight: 600
                    }
                    Text {
                        text: "edit"
                        color: editHover.hovered ? dashboard.textColor : dashboard.tertiaryColor
                        font.family: dashboard.iconFont.family
                        font.pixelSize: 14
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Change the place")

                        HoverHandler {
                            id: editHover
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: {
                                // Pinned and focused, so the field takes the keys
                                dashboard.open(true)
                                placeField.text = ""
                                placeField.visible = true
                                placeField.forceActiveFocus()
                            }
                        }
                    }
                }

                // Searches as the user types (the service waits for a pause); leaving it closes it
                TextField {
                    id: placeField

                    Layout.preferredWidth: 260
                    visible: false
                    leftPadding: 12
                    rightPadding: 12
                    topPadding: 6
                    bottomPadding: 6
                    topInset: 0
                    bottomInset: 0
                    leftInset: 0
                    rightInset: 0
                    placeholderText: qsTr("Search a place")
                    placeholderTextColor: dashboard.tertiaryColor
                    color: dashboard.textColor
                    font.family: dashboard.font.family
                    font.pixelSize: 13
                    background: Rectangle {
                        radius: height / 2
                        color: dashboard.trackColor
                    }
                    onTextEdited: forecast.search(text)
                    onActiveFocusChanged: if (!activeFocus) visible = false
                    Keys.onEscapePressed: visible = false
                }

                ListView {
                    Layout.preferredWidth: 260
                    implicitHeight: Math.min(contentHeight, 96)
                    visible: placeField.visible && placeField.text.length >= 2
                    clip: true
                    model: forecast.searchResults ?? []

                    delegate: Rectangle {
                        id: placeResult

                        required property var modelData

                        width: ListView.view.width
                        implicitHeight: 28
                        radius: 8
                        color: placeHover.hovered ? dashboard.trackColor : "transparent"

                        Label {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            text: placeResult.modelData.name + " · " + placeResult.modelData.region
                        }
                        HoverHandler {
                            id: placeHover
                            cursorShape: Qt.PointingHandCursor
                        }
                        TapHandler {
                            onTapped: {
                                forecast.setLocation(placeResult.modelData)
                                placeField.visible = false
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.alignment: Qt.AlignRight
                    visible: forecast.ready && !placeField.visible
                    spacing: 8

                    Repeater {
                        model: forecast.ready ? [
                            { glyph: "humidity_percentage", value: forecast.values.humidity },
                            { glyph: "air", value: forecast.values.wind },
                            { glyph: "umbrella", value: forecast.values.rain_chance }
                        ] : []

                        delegate: Rectangle {
                            id: pill

                            required property var modelData

                            implicitWidth: pillRow.implicitWidth + 22
                            implicitHeight: 30
                            radius: 15
                            color: Qt.alpha(dashboard.accentColor, 0.14)

                            RowLayout {
                                id: pillRow

                                anchors.centerIn: parent
                                spacing: 6

                                Text {
                                    text: pill.modelData.glyph
                                    color: dashboard.accentColor
                                    font.family: dashboard.iconFont.family
                                    font.pixelSize: 15
                                }
                                Label {
                                    text: pill.modelData.value ?? "--"
                                    font.pixelSize: 12
                                    font.weight: 600
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // The next days in one slim row: the day, its picture and its high and low
    Card {
        Layout.fillWidth: true
        implicitWidth: daysRow.implicitWidth + 28
        implicitHeight: daysRow.implicitHeight + 28
        visible: forecast.days.length > 0

        RowLayout {
            id: daysRow

            anchors.fill: parent
            anchors.margins: 14
            spacing: 6

            Repeater {
                model: forecast.days

                delegate: Rectangle {
                    id: day

                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    implicitHeight: dayColumn.implicitHeight + 16
                    radius: 14
                    color: index === 0 ? Qt.alpha(dashboard.accentColor, 0.14) : "transparent"

                    ColumnLayout {
                        id: dayColumn

                        anchors.centerIn: parent
                        spacing: 2

                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: day.index === 0 ? qsTr("Today")
                                : Qt.locale().standaloneDayName(day.modelData.weekday, Locale.ShortFormat)
                            color: day.index === 0 ? dashboard.accentColor : dashboard.secondaryColor
                            font.pixelSize: 11
                            font.weight: 600
                        }
                        Image {
                            Layout.alignment: Qt.AlignHCenter
                            Layout.preferredWidth: 32
                            Layout.preferredHeight: 32
                            source: dashboard.picture(day.modelData.condition)
                            sourceSize: Qt.size(32, 32)
                        }
                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: `${day.modelData.highText}  ${day.modelData.lowText}`
                            font.pixelSize: 12
                            font.weight: 600
                        }
                    }
                }
            }
        }
    }
}
