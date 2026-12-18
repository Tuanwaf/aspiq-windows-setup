pragma Singleton

// From the amnweb.notes addon (MIT, github.com/amnweb/yasb-addons), unchanged

// Notes shared by every Notes widget on every bar, saved as JSON with FileStore.
import QtQuick
import Yasb
import Yasb.Common

QtObject {
    id: store

    readonly property DataFolder dataFolder: DataFolder {}
    readonly property string defaultPath: dataFolder.file("notes.json")
    readonly property int saveDelay: 500

    // Rows: uid, text, created, updated, pinned. Pinned first, then newest first
    readonly property ListModel notes: ListModel {}
    readonly property int count: notes.count
    readonly property int pinnedCount: _pinnedCount
    readonly property string filePath: _filePath
    readonly property bool loaded: _filePath !== ""
    readonly property string error: _error

    property int _pinnedCount: 0
    property string _error: ""
    property bool _readFailed: false
    property string _filePath: ""
    property string _path: ""

    readonly property Timer _saveTimer: Timer {
        interval: store.saveDelay
        onTriggered: store.save()
    }

    readonly property Connections _quit: Connections {
        target: Qt.application
        function onAboutToQuit() {
            if (store._saveTimer.running)
                store.save()
        }
    }

    // Uses the file at path, "" for the default
    function use(path: string) {
        const target = path.trim() === "" ? defaultPath : path.trim()
        const full = FileStore.resolve(target)
        if (full === _filePath)
            return
        if (_filePath !== "" && _saveTimer.running)
            save()
        _path = target
        _filePath = full
        _error = ""
        _readFailed = false
        const raw = FileStore.read(target)
        if (raw.trim() !== "")
            _load(raw)
        else if (notes.count > 0)
            save()
    }

    function indexOf(uid: string): int {
        for (let i = 0; i < notes.count; i++) {
            if (notes.get(i).uid === uid)
                return i
        }
        return -1
    }

    function note(uid: string): var {
        const i = indexOf(uid)
        if (i < 0)
            return null
        const row = notes.get(i)
        return { uid: row.uid, text: row.text, created: row.created, updated: row.updated, pinned: row.pinned }
    }

    // New notes go above the unpinned ones
    function add(text: string): string {
        const now = Date.now()
        const uid = now.toString(36) + Math.random().toString(36).slice(2, 8)
        notes.insert(_pinnedCount, { uid: uid, text: text, created: now, updated: now, pinned: false })
        _changed()
        return uid
    }

    function update(uid: string, text: string) {
        const i = indexOf(uid)
        if (i < 0 || notes.get(i).text === text)
            return
        notes.setProperty(i, "text", text)
        notes.setProperty(i, "updated", Date.now())
        _changed()
    }

    function remove(uid: string) {
        const i = indexOf(uid)
        if (i < 0)
            return
        if (notes.get(i).pinned)
            _pinnedCount--
        notes.remove(i)
        _changed()
    }

    // Pinned notes move to the top, unpinned ones back below the pinned
    function togglePin(uid: string) {
        const i = indexOf(uid)
        if (i < 0)
            return
        const pinned = !notes.get(i).pinned
        notes.setProperty(i, "pinned", pinned)
        if (pinned) {
            notes.move(i, 0, 1)
            _pinnedCount++
        } else {
            _pinnedCount--
            notes.move(i, _pinnedCount, 1)
        }
        _changed()
    }

    // Removes a note left empty
    function dropIfEmpty(uid: string) {
        const n = note(uid)
        if (n && n.text.trim() === "")
            remove(uid)
    }

    function save() {
        _saveTimer.stop()
        if (_filePath === "" || _readFailed)
            return
        const list = []
        for (let i = 0; i < notes.count; i++) {
            const row = notes.get(i)
            list.push({ uid: row.uid, text: row.text, created: row.created, updated: row.updated, pinned: row.pinned })
        }
        if (FileStore.write(_path, JSON.stringify({ version: 1, notes: list }, null, 2)))
            _error = ""
        else
            _error = qsTr("%1 could not be written. YASB's log says why.").arg(_filePath)
    }

    // A file that can't be read is never written over
    function _load(raw: string) {
        let list
        try {
            list = JSON.parse(raw).notes
            if (!Array.isArray(list))
                throw new Error(qsTr("it holds no list of notes"))
        } catch (e) {
            _error = qsTr("%1 could not be read: %2").arg(_filePath).arg(e.message)
            _readFailed = true
            console.warn("Notes:", _error)
            return
        }
        notes.clear()
        notes.append(list)
        _pinnedCount = list.filter(n => n.pinned).length
    }

    function _changed() {
        if (!_readFailed)
            _saveTimer.restart()
    }
}
