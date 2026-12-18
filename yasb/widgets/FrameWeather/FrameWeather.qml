pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../FrameWelcome"

// The weather's picture over the temperature, for a vertical bar. Now and the next days show in the bar's shared
// panel. It saves `place` under locationId, which FrameDashboard reads too; with no place it shows the one saved
// there, such as one chosen in YASB's Weather widget.
Item {
    id: weather

    required property BarBase bar
    readonly property Theme theme: bar.theme

    property string locationId: "weather"
    // The place to show: a name and its coordinates, such as
    // ({ name: "Lisbon", region: "Lisbon", country: "Portugal", latitude: 38.72, longitude: -9.14 }); null keeps the saved one
    property var place: null
    // metric or imperial
    property string units: ThemeSettings.units
    property int forecastDays: 5
    property int iconSize: 20
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property font valueFont
    valueFont.family: theme.bar.font.family
    valueFont.pixelSize: 12
    valueFont.weight: 600
    property font popupFont
    popupFont.family: theme.popup.font.family
    popupFont.pixelSize: 12

    readonly property var pictures: ({
        sunnyDay: "icons/sunny-day.svg",
        clearNight: "icons/clear-night.svg",
        cloudyDay: "icons/cloudy-day.svg",
        cloudyNight: "icons/cloudy-night.svg",
        foggyDay: "icons/foggy.svg",
        foggyNight: "icons/foggy.svg",
        drizzleDay: "icons/drizzle.svg",
        drizzleNight: "icons/drizzle.svg",
        rainyDay: "icons/rainy-day.svg",
        rainyNight: "icons/rainy-night.svg",
        snowyDay: "icons/snowy.svg",
        snowyNight: "icons/snowy.svg",
        thunderstormDay: "icons/thunderstorm.svg",
        thunderstormNight: "icons/thunderstorm.svg",
        default: "icons/sunny-day.svg"
    })
    readonly property var values: forecast.values

    function picture(condition: string): url {
        return Qt.resolvedUrl(pictures[condition] ?? pictures["default"])
    }

    property Component popout: Component {
        ColumnLayout {
            spacing: 6

            Text {
                text: forecast.hasLocation ? weather.values.location : qsTr("Choose a place in YASB's Weather widget")
                color: weather.secondaryColor
                font.family: weather.popupFont.family
                font.pixelSize: 12
            }

            RowLayout {
                visible: forecast.ready
                spacing: 12

                Image {
                    Layout.preferredWidth: 44
                    Layout.preferredHeight: 44
                    source: weather.picture(forecast.condition)
                    sourceSize: Qt.size(44, 44)
                }

                ColumnLayout {
                    spacing: 0

                    Text {
                        text: weather.values.temp
                        color: weather.textColor
                        font.family: weather.popupFont.family
                        font.pixelSize: 28
                        font.weight: 600
                    }

                    Text {
                        text: weather.values.condition_text
                        color: weather.secondaryColor
                        font.family: weather.popupFont.family
                        font.pixelSize: 12
                    }
                }
            }

            Text {
                visible: forecast.ready
                text: qsTr("Feels like %1, min %2, max %3").arg(weather.values.feelslike).arg(weather.values.min_temp).arg(weather.values.max_temp)
                color: weather.secondaryColor
                font.family: weather.popupFont.family
                font.pixelSize: 12
            }

            Text {
                visible: forecast.ready
                text: qsTr("Humidity %1, wind %2").arg(weather.values.humidity).arg(weather.values.wind)
                color: weather.secondaryColor
                font.family: weather.popupFont.family
                font.pixelSize: 12
            }

            GridLayout {
                Layout.topMargin: 6
                visible: forecast.ready
                columns: 4
                columnSpacing: 12
                rowSpacing: 4

                Repeater {
                    model: forecast.days

                    delegate: Item {
                        id: day

                        required property var modelData
                        required property int index

                        Layout.columnSpan: 4
                        Layout.fillWidth: true
                        implicitWidth: dayRow.implicitWidth
                        implicitHeight: dayRow.implicitHeight

                        RowLayout {
                            id: dayRow

                            width: parent.width
                            spacing: 12

                            Text {
                                Layout.preferredWidth: 72
                                text: day.index === 0 ? qsTr("Today") : Qt.locale().standaloneDayName(day.modelData.weekday, Locale.ShortFormat)
                                color: weather.textColor
                                font.family: weather.popupFont.family
                                font.pixelSize: 12
                            }

                            Image {
                                Layout.preferredWidth: 18
                                Layout.preferredHeight: 18
                                source: weather.picture(day.modelData.condition)
                                sourceSize: Qt.size(18, 18)
                            }

                            Text {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignRight
                                text: day.modelData.highText
                                color: weather.textColor
                                font.family: weather.popupFont.family
                                font.pixelSize: 12
                            }

                            Text {
                                Layout.preferredWidth: 36
                                horizontalAlignment: Text.AlignRight
                                text: day.modelData.lowText
                                color: weather.tertiaryColor
                                font.family: weather.popupFont.family
                                font.pixelSize: 12
                            }
                        }
                    }
                }
            }
        }
    }

    implicitWidth: iconSize
    implicitHeight: column.implicitHeight + 4

    WeatherForecast {
        id: forecast
        hideDecimal: true
        locationId: weather.locationId
        units: weather.units
        forecastDays: weather.forecastDays
        // Setting the same place again keeps its forecast, so this only fetches when the place changes
        Component.onCompleted: {
            if (weather.place)
                setLocation(weather.place)
        }
    }

    Column {
        id: column

        anchors.centerIn: parent
        spacing: 2

        Image {
            anchors.horizontalCenter: parent.horizontalCenter
            width: weather.iconSize
            height: weather.iconSize
            source: weather.picture(forecast.condition)
            sourceSize: Qt.size(weather.iconSize, weather.iconSize)
        }
    }
}
