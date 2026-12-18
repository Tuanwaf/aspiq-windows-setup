pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Yasb
import Yasb.Bar
import Yasb.Themes
import "../../layouts"

// Notes and tasks in a panel that grows out of the right end of the top bar while the pointer rests there. They are
// kept by NotesStore and TodoStore, from the amnweb.notes and amnweb.todo addons, in the theme's data folder, and the Todo store's
// reminders toast tasks due today or tomorrow once a day. Clicking in the panel keeps it open for typing; Escape or a
// click elsewhere closes it.
Item {
    id: notes

    required property BarBase bar
    readonly property Theme theme: bar.theme

    // Length of the stretch at the bar's right end that opens the panel, in pixels
    property int hoverLength: 160
    property int panelWidth: 360
    // The lists grow with their rows up to this height, then scroll
    property int listMaxHeight: 420
    // How a note's last change and a task's date beyond tomorrow are shown, as Qt.formatDateTime takes them
    property string noteDateFormat: "d MMM, HH:mm"
    property string dueFormat: "ddd, d MMM"
    // 0 notes, 1 tasks
    property int tab: 0
    // The task whose date the calendar sets, or "" while the tasks show
    property string pickingUid: ""
    property date pickerMonth: new Date()
    property bool showDone: false
    property color cardColor: theme.colors.card
    property color textColor: theme.colors.text
    property color secondaryColor: theme.colors.textSecondary
    property color tertiaryColor: theme.colors.textTertiary
    property color accentColor: theme.colors.accent
    property color textOnAccentColor: theme.colors.textOnAccent
    property color hoverColor: theme.colors.hover
    property color highColor: theme.colors.critical
    property color lowColor: theme.colors.warning
    property font font
    font.family: theme.popup.font.family
    font.pixelSize: 12
    property font smallFont
    smallFont.family: theme.popup.font.family
    smallFont.pixelSize: 11
    property font iconFont
    iconFont.family: theme.popup.iconFont.family
    iconFont.pixelSize: 18

    // The bar hides widgets with no size, so the panel takes the hover stretch; nothing is drawn there
    implicitWidth: hoverLength
    implicitHeight: bar.height

    // Earlier versions kept the notes and tasks in the amnweb.notes and amnweb.todo files straight in %LOCALAPPDATA%\YASB;
    // they move to the theme's data folder once
    readonly property var oldFiles: [["%LOCALAPPDATA%/YASB/amnweb.notes.json", NotesStore.defaultPath],
        ["%LOCALAPPDATA%/YASB/amnweb.todo.json", TodoStore.defaultPath]]

    Process {
        id: removeOld
    }

    Component.onCompleted: {
        const moved = []
        for (const [old, now] of oldFiles) {
            if (now !== "" && FileStore.exists(old) && !FileStore.exists(now) && FileStore.write(now, FileStore.read(old)))
                moved.push(FileStore.resolve(old))
        }
        if (moved.length > 0) {
            removeOld.command = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", "Remove-Item -LiteralPath "
                + moved.map(path => `'${path.replace(/'/g, "''")}'`).join(", ") + " -ErrorAction SilentlyContinue; exit 0"]
            removeOld.run()
        }
        NotesStore.use("")
        TodoStore.use("")
    }
    Component.onDestruction: drawer.hide()

    function dueLabel(due: string): string {
        if (due === "")
            return ""
        if (due === TodoStore.today)
            return qsTr("Today")
        if (due === TodoStore.tomorrow)
            return qsTr("Tomorrow")
        if (due === TodoStore.yesterday)
            return qsTr("Yesterday")
        return Qt.formatDate(TodoStore.toDate(due), dueFormat)
    }

    function groupTitle(group: string): string {
        return { overdue: qsTr("Overdue"), today: qsTr("Today"), upcoming: qsTr("Upcoming"), none: qsTr("No date") }[group] ?? ""
    }

    function pick(uid: string) {
        const due = TodoStore.task(uid)?.due ?? ""
        pickerMonth = due ? TodoStore.toDate(due) : new Date()
        pickingUid = uid
    }

    function setDue(due: string) {
        TodoStore.setDue(pickingUid, due)
        pickingUid = ""
    }

    function copy(text: string) {
        clipboard.text = text
        clipboard.selectAll()
        clipboard.copy()
    }

    TextEdit {
        id: clipboard
        visible: false
    }

    HoverHandler {
        id: zoneHover

        onHoveredChanged: {
            if (hovered)
                drawer.open(false)
        }
    }

    component IconButton: Text {
        id: button

        signal clicked

        color: hover.hovered ? notes.accentColor : notes.secondaryColor
        font: notes.iconFont

        HoverHandler {
            id: hover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: button.clicked()
        }
    }

    // A pill with a label, for the calendar's quick dates and the done tasks' toggle
    component Chip: Rectangle {
        id: chip

        property string label
        property bool on: false
        signal clicked

        implicitWidth: chipLabel.implicitWidth + 20
        implicitHeight: 28
        radius: height / 2
        color: on ? notes.accentColor : chipHover.hovered ? notes.hoverColor : notes.cardColor

        Text {
            id: chipLabel
            anchors.centerIn: parent
            text: chip.label
            color: chip.on ? notes.textOnAccentColor : notes.textColor
            font: notes.smallFont
        }
        HoverHandler {
            id: chipHover
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            onTapped: chip.clicked()
        }
    }

    // A hover-opened panel leaves the keys with the app in front, so typing pins it first
    component Field: TextField {
        // Fluent reads these from a style config that isn't there once the background is replaced
        leftPadding: 12
        rightPadding: 12
        topPadding: 10
        bottomPadding: 10
        topInset: 0
        bottomInset: 0
        leftInset: 0
        rightInset: 0
        color: notes.textColor
        placeholderTextColor: notes.secondaryColor
        font: notes.font
        background: Rectangle {
            radius: 12
            color: notes.cardColor
        }
        onPressed: {
            drawer.open(true)
            forceActiveFocus()
        }
    }

    FrameDrawer {
        id: drawer

        bar: notes.bar
        align: "end"
        keepOpen: zoneHover.hovered
        title: "Frame Notes"
        onShownChanged: {
            if (!shown)
                notes.pickingUid = ""
        }

        // A layout sizes itself from its children, so the width is held by an item around it
        Item {
            implicitWidth: notes.panelWidth
            implicitHeight: column.implicitHeight

            ColumnLayout {
                id: column

                width: parent.width
                spacing: 10

                RowLayout {
                    spacing: 6

                    Repeater {
                        model: [
                            { icon: "sticky_note_2", name: qsTr("Notes"), count: NotesStore.count },
                            { icon: "checklist", name: qsTr("Tasks"), count: TodoStore.openCount }
                        ]

                        Rectangle {
                            id: tabButton

                            required property var modelData
                            required property int index
                            readonly property bool current: notes.tab === index

                            Layout.fillWidth: true
                            implicitHeight: 36
                            radius: height / 2
                            color: current ? notes.accentColor : tabHover.hovered ? notes.hoverColor : notes.cardColor

                            Row {
                                anchors.centerIn: parent
                                spacing: 6

                                Text {
                                    text: tabButton.modelData.icon
                                    color: tabButton.current ? notes.textOnAccentColor : notes.textColor
                                    font: notes.iconFont
                                }
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: `${tabButton.modelData.name}  ${tabButton.modelData.count}`
                                    color: tabButton.current ? notes.textOnAccentColor : notes.textColor
                                    font: notes.font
                                }
                            }

                            HoverHandler {
                                id: tabHover
                                cursorShape: Qt.PointingHandCursor
                            }
                            TapHandler {
                                onTapped: {
                                    notes.tab = tabButton.index
                                    notes.pickingUid = ""
                                }
                            }
                        }
                    }
                }

                Field {
                    Layout.fillWidth: true
                    visible: notes.pickingUid === ""
                    placeholderText: notes.tab === 0 ? qsTr("New note…") : qsTr("New task…")
                    onAccepted: {
                        if (text.trim() === "")
                            return
                        if (notes.tab === 0)
                            NotesStore.add(text.trim())
                        else
                            TodoStore.add(text.trim())
                        text = ""
                    }
                }

                // Notes: each one is edited where it is; pinned ones stay on top, emptied ones are dropped
                ListView {
                    visible: notes.tab === 0
                    Layout.fillWidth: true
                    implicitHeight: Math.min(contentHeight, notes.listMaxHeight)
                    clip: true
                    spacing: 6
                    model: NotesStore.notes

                    delegate: Rectangle {
                        id: noteCard

                        required property string uid
                        required property string text
                        required property bool pinned
                        required property real updated

                        width: ListView.view.width
                        implicitHeight: noteText.implicitHeight + noteDate.implicitHeight + 10
                        radius: 12
                        color: notes.cardColor
                        border.width: pinned ? 1 : 0
                        border.color: notes.accentColor

                        TextArea {
                            id: noteText

                            anchors.left: parent.left
                            anchors.right: noteButtons.left
                            anchors.top: parent.top
                            text: noteCard.text
                            color: notes.textColor
                            font: notes.font
                            wrapMode: TextEdit.Wrap
                            background: null
                            leftPadding: 12
                            rightPadding: 8
                            topPadding: 10
                            bottomPadding: 4
                            topInset: 0
                            bottomInset: 0
                            leftInset: 0
                            rightInset: 0

                            onPressed: {
                                drawer.open(true)
                                forceActiveFocus()
                            }
                            onTextChanged: NotesStore.update(noteCard.uid, text)
                            onEditingFinished: NotesStore.dropIfEmpty(noteCard.uid)
                        }

                        Text {
                            id: noteDate

                            anchors.left: parent.left
                            anchors.leftMargin: 12
                            anchors.top: noteText.bottom
                            text: Qt.formatDateTime(new Date(noteCard.updated), notes.noteDateFormat)
                            color: notes.tertiaryColor
                            font: notes.smallFont
                        }

                        Row {
                            id: noteButtons

                            anchors.right: parent.right
                            anchors.rightMargin: 10
                            anchors.top: parent.top
                            anchors.topMargin: 8
                            spacing: 4

                            IconButton {
                                text: "content_copy"
                                onClicked: notes.copy(noteCard.text)
                            }
                            IconButton {
                                text: "push_pin"
                                color: noteCard.pinned ? notes.accentColor : notes.secondaryColor
                                onClicked: NotesStore.togglePin(noteCard.uid)
                            }
                            IconButton {
                                text: "delete"
                                onClicked: NotesStore.remove(noteCard.uid)
                            }
                        }
                    }
                }

                // Open tasks under a heading for each group, then the done ones when shown
                ListView {
                    id: taskList

                    visible: notes.tab === 1 && notes.pickingUid === ""
                    Layout.fillWidth: true
                    implicitHeight: Math.min(contentHeight, notes.listMaxHeight)
                    clip: true
                    spacing: 6
                    model: TodoStore.openTasks
                    delegate: taskRow
                    section.property: "group"
                    section.delegate: Text {
                        required property string section

                        topPadding: 6
                        bottomPadding: 2
                        leftPadding: 4
                        text: notes.groupTitle(section)
                        color: section === "overdue" ? notes.highColor : notes.secondaryColor
                        font: notes.smallFont
                    }
                    footer: Column {
                        width: ListView.view.width
                        topPadding: 10
                        spacing: 6

                        Row {
                            visible: TodoStore.doneCount > 0
                            spacing: 6

                            Chip {
                                label: qsTr("Done (%1)").arg(TodoStore.doneCount)
                                on: notes.showDone
                                onClicked: notes.showDone = !notes.showDone
                            }
                            Chip {
                                visible: notes.showDone
                                label: qsTr("Clear")
                                onClicked: TodoStore.clearDone()
                            }
                        }

                        Repeater {
                            model: notes.showDone ? TodoStore.doneTasks : null
                            delegate: taskRow
                        }
                    }
                }

                // The calendar for a task's date, in place of the tasks while it shows
                ColumnLayout {
                    visible: notes.tab === 1 && notes.pickingUid !== ""
                    Layout.fillWidth: true
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true

                        IconButton {
                            text: "arrow_back"
                            onClicked: notes.pickingUid = ""
                        }
                        Text {
                            Layout.fillWidth: true
                            text: qsTr("Due date for %1").arg(TodoStore.task(notes.pickingUid)?.text ?? "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: notes.textColor
                            font: notes.font
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: 6

                        Chip {
                            label: qsTr("Today")
                            onClicked: notes.setDue(TodoStore.today)
                        }
                        Chip {
                            label: qsTr("Tomorrow")
                            onClicked: notes.setDue(TodoStore.tomorrow)
                        }
                        Chip {
                            label: qsTr("Next week")
                            onClicked: notes.setDue(TodoStore.dateKey(new Date(Date.now() + 7 * 86400000)))
                        }
                        Chip {
                            label: qsTr("No date")
                            onClicked: notes.setDue("")
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: calendar.implicitHeight + 20
                        radius: 12
                        color: notes.cardColor

                        ColumnLayout {
                            id: calendar

                            anchors.fill: parent
                            anchors.margins: 10
                            spacing: 4

                            RowLayout {
                                IconButton {
                                    text: "chevron_left"
                                    onClicked: notes.pickerMonth = new Date(notes.pickerMonth.getFullYear(), notes.pickerMonth.getMonth() - 1, 1)
                                }
                                Text {
                                    Layout.fillWidth: true
                                    horizontalAlignment: Text.AlignHCenter
                                    text: Qt.formatDate(notes.pickerMonth, "MMMM yyyy")
                                    color: notes.textColor
                                    font: notes.font
                                }
                                IconButton {
                                    text: "chevron_right"
                                    onClicked: notes.pickerMonth = new Date(notes.pickerMonth.getFullYear(), notes.pickerMonth.getMonth() + 1, 1)
                                }
                            }

                            DayOfWeekRow {
                                Layout.fillWidth: true
                                locale: grid.locale
                                delegate: Text {
                                    required property string shortName
                                    horizontalAlignment: Text.AlignHCenter
                                    text: shortName
                                    color: notes.tertiaryColor
                                    font: notes.smallFont
                                }
                            }

                            MonthGrid {
                                id: grid

                                Layout.fillWidth: true
                                month: notes.pickerMonth.getMonth()
                                year: notes.pickerMonth.getFullYear()
                                locale: Qt.locale()

                                delegate: Item {
                                    id: day

                                    required property var model
                                    readonly property string key: TodoStore.dateKey(new Date(model.year, model.month, model.day))
                                    readonly property bool selected: key === (TodoStore.task(notes.pickingUid)?.due ?? "")

                                    implicitWidth: 30
                                    implicitHeight: 30

                                    Rectangle {
                                        anchors.centerIn: parent
                                        width: 30
                                        height: 30
                                        radius: 15
                                        color: day.selected ? notes.accentColor : dayHover.hovered ? notes.hoverColor : "transparent"
                                        border.width: day.key === TodoStore.today && !day.selected ? 1 : 0
                                        border.color: notes.accentColor
                                    }

                                    Text {
                                        anchors.centerIn: parent
                                        text: day.model.day
                                        color: day.selected ? notes.textOnAccentColor
                                            : day.model.month === grid.month ? notes.textColor : notes.tertiaryColor
                                        font: notes.smallFont
                                    }
                                    HoverHandler {
                                        id: dayHover
                                        cursorShape: Qt.PointingHandCursor
                                    }
                                    TapHandler {
                                        onTapped: notes.setDue(day.key)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // One task: the check, its text edited in place, its date under it, and its priority, date and delete buttons
    Component {
        id: taskRow

        Rectangle {
            id: taskCard

            required property string uid
            required property string text
            required property string group
            required property string due
            required property int priority
            readonly property bool done: group === "done"

            width: parent?.width ?? 0
            implicitHeight: Math.max(taskText.implicitHeight + (due ? dueText.implicitHeight : 0), 28) + 12
            radius: 12
            color: notes.cardColor
            opacity: done ? 0.6 : 1

            // The priority as a stripe down the card's left edge
            Rectangle {
                visible: taskCard.priority > 0 && !taskCard.done
                x: 0
                width: 3
                height: parent.height - 16
                anchors.verticalCenter: parent.verticalCenter
                radius: 1.5
                color: taskCard.priority === 2 ? notes.highColor : notes.lowColor
            }

            IconButton {
                id: check

                anchors.left: parent.left
                anchors.leftMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                text: taskCard.done ? "check_circle" : "radio_button_unchecked"
                color: taskCard.done ? notes.accentColor : notes.secondaryColor
                onClicked: TodoStore.setDone(taskCard.uid, !taskCard.done)
            }

            TextField {
                id: taskText

                anchors.left: check.right
                anchors.leftMargin: 4
                anchors.right: taskButtons.left
                anchors.top: parent.top
                anchors.topMargin: 6
                text: taskCard.text
                readOnly: taskCard.done
                color: notes.textColor
                font.family: notes.font.family
                font.pixelSize: notes.font.pixelSize
                font.strikeout: taskCard.done
                background: null
                leftPadding: 6
                rightPadding: 6
                topPadding: 4
                bottomPadding: 2
                topInset: 0
                bottomInset: 0
                leftInset: 0
                rightInset: 0
                onPressed: {
                    if (readOnly)
                        return
                    drawer.open(true)
                    forceActiveFocus()
                }
                // An emptied task is removed; Escape puts the text back
                onEditingFinished: {
                    if (text.trim() === "")
                        TodoStore.remove(taskCard.uid)
                    else
                        TodoStore.setText(taskCard.uid, text.trim())
                }
                Keys.onEscapePressed: {
                    text = taskCard.text
                    focus = false
                }
            }

            Row {
                id: dueText

                readonly property color tint: taskCard.group === "overdue" ? notes.highColor
                    : taskCard.group === "today" ? notes.accentColor : notes.secondaryColor

                visible: taskCard.due !== ""
                anchors.left: taskText.left
                anchors.leftMargin: 6
                anchors.top: taskText.bottom
                spacing: 4

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "event"
                    color: dueText.tint
                    font.family: notes.iconFont.family
                    font.pixelSize: 13
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: notes.dueLabel(taskCard.due)
                    color: dueText.tint
                    font: notes.smallFont
                }
            }

            Row {
                id: taskButtons

                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                // None, low, high, none again
                IconButton {
                    visible: !taskCard.done
                    text: "flag"
                    color: taskCard.priority === 2 ? notes.highColor
                        : taskCard.priority === 1 ? notes.lowColor : notes.secondaryColor
                    onClicked: TodoStore.setPriority(taskCard.uid, (taskCard.priority + 1) % 3)
                }
                IconButton {
                    visible: !taskCard.done
                    text: "calendar_month"
                    color: taskCard.due !== "" ? notes.accentColor : notes.secondaryColor
                    onClicked: notes.pick(taskCard.uid)
                }
                IconButton {
                    text: "delete"
                    onClicked: TodoStore.remove(taskCard.uid)
                }
            }
        }
    }
}
