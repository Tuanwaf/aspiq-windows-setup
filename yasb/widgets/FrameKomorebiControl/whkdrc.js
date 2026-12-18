.pragma library

// From amnweb.whkd, the WHKD Hotkeys addon by amnweb (yasb-addons), unchanged past this comment.

// Reads and changes the text of a whkdrc. Every change keeps the lines it doesn't touch.

// whkd's key names by Windows virtual-key code
const NAMES = {
    8: "back", 9: "tab", 12: "clear", 13: "return", 16: "shift", 17: "ctrl", 18: "alt", 19: "pause", 20: "capital",
    27: "escape", 32: "space", 33: "prior", 34: "next", 35: "end", 36: "home", 37: "left", 38: "up", 39: "right",
    40: "down", 41: "select", 42: "print", 43: "execute", 44: "snapshot", 45: "insert", 46: "delete", 47: "help",
    91: "win", 92: "rwin", 93: "apps", 95: "sleep", 106: "multiply", 107: "add", 108: "separator", 109: "subtract",
    110: "decimal", 111: "divide", 144: "numlock", 145: "scroll", 160: "lshift", 161: "rshift", 162: "lctrl",
    163: "rctrl", 164: "lalt", 165: "ralt", 166: "browser_back", 167: "browser_forward", 168: "browser_refresh",
    169: "browser_stop", 170: "browser_search", 171: "browser_favorites", 172: "browser_home", 173: "volume_mute",
    174: "volume_down", 175: "volume_up", 176: "media_next_track", 177: "media_prev_track", 178: "media_stop",
    179: "media_play_pause", 180: "launch_mail", 181: "launch_media_select", 182: "launch_app1", 183: "launch_app2",
    186: "oem_1", 187: "oem_plus", 188: "oem_comma", 189: "oem_minus", 190: "oem_period", 191: "oem_2", 192: "oem_3",
    219: "oem_4", 220: "oem_5", 221: "oem_6", 222: "oem_7", 223: "oem_8", 226: "oem_102", 246: "attn", 247: "crsel",
    248: "exsel", 250: "play", 251: "zoom", 253: "pa1", 254: "oem_clear"
}
for (let i = 0; i < 10; i++) {
    NAMES[48 + i] = String(i)
    NAMES[96 + i] = `numpad${i}`
}
for (let i = 0; i < 26; i++)
    NAMES[65 + i] = String.fromCharCode(97 + i)
for (let i = 0; i < 24; i++)
    NAMES[112 + i] = `f${i + 1}`

const KNOWN = new Set(Object.values(NAMES))
const OTHER_NAMES = {
    control: "ctrl", menu: "alt", lwin: "win", lcontrol: "lctrl", rcontrol: "rctrl", lmenu: "lalt", rmenu: "ralt"
}
// A recorded left or right modifier is written as either
const EITHER_SIDE = {
    rwin: "win", lshift: "shift", rshift: "shift", lctrl: "ctrl", rctrl: "ctrl", lalt: "alt", ralt: "alt"
}
const MODIFIERS = ["win", "ctrl", "alt", "shift"]

const HOTKEY = /^\s*(\w+(?:\s*\+\s*\w+)*)\s*([:\[])\s*(.*)$/
const APP_COMMAND = /^\s*([A-Za-z_]\w*(?:\s+[A-Za-z_]\w*)*)\s*:\s*(.*)$/

// One name for each key, however the file writes it
function keyName(key) {
    const name = key.toLowerCase().replace(/^(vk_)+/, "")
    return OTHER_NAMES[name] ?? name
}

function isKey(key) {
    return KNOWN.has(keyName(key))
}

function splitKeys(text) {
    return text.split("+").map(key => key.trim())
}

// The keys of a recorded combination in the order whkd wants: modifiers first, the key that triggers it last
function keysFromCodes(codes) {
    const keys = codes.map(code => NAMES[code]).filter(key => key).map(key => EITHER_SIDE[key] ?? key)
    return [...MODIFIERS.filter(key => keys.includes(key)), ...keys.filter(key => !MODIFIERS.includes(key))]
}

function sameKeys(one, other) {
    const names = keys => [...new Set(keys.map(keyName))].sort().join()
    return one.length > 0 && names(one) === names(other)
}

// whkd ends a command at the first #
function withoutComment(text) {
    return text.replace(/\s*#.*$/, "").trim()
}

function commentOf(line) {
    return line.match(/\s*#.*$/)?.[0] ?? ""
}

// hotkeys: [{ keys, section, block, start, end, commands: [{ app, command, line }] }], app "" for every other app
// sections: their titles, "" for hotkeys above the first comment
// problem: null, or { kind: "shell" | "none" | "key" | "line", line, key }, the first thing whkd can't read
function parse(text) {
    const lines = text.split(/\r?\n/)
    const file = { lines: lines, shell: "", pause: [], pauseHook: "", sections: [""], hotkeys: [], problem: null }
    let title = null
    let inCommentedBlock = false

    function report(kind, line, key) {
        file.problem = file.problem ?? { kind: kind, line: line + 1, key: key ?? "" }
    }

    for (let i = 0; i < lines.length; i++) {
        const line = lines[i]
        const trimmed = line.trim()
        if (trimmed === "")
            continue
        if (trimmed.startsWith("#")) {
            // A comment is the title of the hotkeys under it, unless it is a hotkey turned off
            const comment = trimmed.replace(/^[#\s]+|[#\s]+$/g, "")
            const off = comment.match(HOTKEY)
            if (inCommentedBlock) {
                inCommentedBlock = !comment.startsWith("]")
            } else if (off && splitKeys(off[1]).every(isKey)) {
                inCommentedBlock = off[2] === "["
            } else {
                const name = comment.replace(/^[-=*~\s]+|[-=*~\s]+$/g, "")
                title = name || title
            }
            continue
        }
        inCommentedBlock = false

        const directive = file.hotkeys.length === 0 ? trimmed.match(/^\.(shell|pause_hook|pause)\s+(.*)$/) : null
        if (directive) {
            const value = withoutComment(directive[2])
            if (directive[1] === "shell")
                file.shell = value
            else if (directive[1] === "pause")
                file.pause = splitKeys(value)
            else
                file.pauseHook = value
            title = null
            continue
        }

        const match = line.match(HOTKEY)
        const block = match?.[2] === "["
        const previous = file.hotkeys[file.hotkeys.length - 1]
        const hotkey = { keys: [], section: 0, block: block, start: i, end: i, commands: [] }
        if (match && !block) {
            hotkey.commands.push({ app: "", command: withoutComment(match[3]), line: i })
        } else if (match && !(previous && !previous.block)) {
            // whkd reads hotkeys with apps only above all others
            let end = i
            let entry = withoutComment(match[3])
            while (end < lines.length && !entry.startsWith("]")) {
                const found = entry.match(APP_COMMAND)
                if (found)
                    hotkey.commands.push({ app: found[1] === "Default" ? "" : found[1], command: found[2], line: end })
                else if (entry !== "")
                    break
                end++
                entry = withoutComment(lines[end] ?? "")
            }
            if (end < lines.length && entry.startsWith("]"))
                hotkey.end = end
            else
                hotkey.commands = []
        }
        if (hotkey.commands.length === 0 || (!block && hotkey.commands[0].command === "")) {
            // whkd drops this line and everything under it
            report("line", i)
            break
        }
        hotkey.keys = splitKeys(match[1])
        const unknown = hotkey.keys.find(key => !isKey(key))
        if (unknown !== undefined)
            report("key", i, unknown)
        if (title !== null) {
            file.sections.push(title)
            title = null
        }
        hotkey.section = file.sections.length - 1
        file.hotkeys.push(hotkey)
        i = hotkey.end
    }
    // Without either of these whkd doesn't start
    if (!["pwsh", "powershell", "cmd"].includes(file.shell))
        file.problem = { kind: "shell", line: 0, key: "" }
    else if (!file.hotkeys.some(hotkey => !hotkey.block))
        report("none", -1)
    return file
}

function hotkeyLine(keys, command, like) {
    const head = keys.join(" + ")
    const colon = like.indexOf(":")
    return `${head.padEnd(Math.max(head.length + 1, colon))}: ${command}`
}

function appLine(app, command, like) {
    const indent = like.match(/^\s*/)[0] || "    "
    const colon = like.indexOf(":")
    return `${(indent + (app || "Default")).padEnd(Math.max(indent.length + (app || "Default").length + 1, colon))}: ${command}`
}

function blockLines(lines, old, keys, commands) {
    const width = Math.max(...commands.map(entry => (entry.app || "Default").length))
    const fresh = entry => `    ${(entry.app || "Default").padEnd(width)} : ${entry.command}`
    if (!old?.block || old.commands.some(entry => entry.line === old.start))
        return [`${keys.join(" + ")} [`, ...commands.map(fresh), "]"]
    const result = [`${keys.join(" + ")} [${commentOf(lines[old.start])}`]
    let like = "    "
    for (let i = old.start + 1; i < old.end; i++) {
        if (!old.commands.some(entry => entry.line === i)) {
            result.push(lines[i])
            continue
        }
        const entry = commands.find(entry => entry.line === i)
        like = lines[i]
        if (entry)
            result.push(appLine(entry.app, entry.command, like) + commentOf(like))
    }
    result.push(...commands.filter(entry => entry.line < 0).map(entry => appLine(entry.app, entry.command, like)), lines[old.end])
    return result
}

// The text with edits applied: [{ at, remove, insert }], whose lines don't overlap
function apply(lines, edits) {
    const result = [...lines]
    for (const edit of [...edits].sort((a, b) => b.at - a.at || b.remove - a.remove))
        result.splice(edit.at, edit.remove, ...edit.insert)
    return result.join("\n").replace(/\s*$/, "\n")
}

function removal(hotkey) {
    return { at: hotkey.start, remove: hotkey.end - hotkey.start + 1, insert: [] }
}

// Saves a hotkey over the one at `index`, or as a new one at the end of `section` when index is -1, or in a new section
// named `title` when section is -1 too. `replaced` is the index of another hotkey it takes the place of, or -1.
function save(file, index, section, keys, commands, replaced, title) {
    const old = file.hotkeys[index] ?? null
    const block = commands.some(entry => entry.app !== "") || (old?.block ?? false)
    const edits = replaced < 0 ? [] : [removal(file.hotkeys[replaced])]
    const lastBlock = file.hotkeys.filter(hotkey => hotkey.block).pop()
    if (old && old.block === block) {
        const lines = block ? blockLines(file.lines, old, keys, commands)
            : [hotkeyLine(keys, commands[0].command, file.lines[old.start]) + commentOf(file.lines[old.start])]
        edits.push({ at: old.start, remove: old.end - old.start + 1, insert: lines })
    } else if (block) {
        // Above every hotkey without apps, where whkd looks for it
        const directives = file.lines.map((line, i) => /^\s*\.(shell|pause)/.test(line) ? i : -1)
        const at = (lastBlock ? lastBlock.end : Math.max(...directives)) + 1
        const lines = blockLines(file.lines, null, keys, commands)
        edits.push({ at: at, remove: 0, insert: ["", ...lines, ...(file.lines[at]?.trim() ? [""] : [])] })
        if (old)
            edits.push(removal(old))
    } else if (section < 0) {
        // Under the last hotkey and the comments that follow it
        const last = file.hotkeys[file.hotkeys.length - 1]
        let at = last ? last.end + 1 : file.lines.length
        while (file.lines[at]?.trim().startsWith("#"))
            at++
        const gap = line => line?.trim() ? [""] : []
        edits.push({ at: at, remove: 0, insert: [...gap(file.lines[at - 1]), `# ${title}`,
            hotkeyLine(keys, commands[0].command, ""), ...gap(file.lines[at])] })
    } else {
        const last = file.hotkeys.filter(hotkey => hotkey.section === section).pop() ?? file.hotkeys[file.hotkeys.length - 1]
        const at = last ? Math.max(last.end, lastBlock?.end ?? 0) + 1 : file.lines.length
        const like = last && !last.block ? file.lines[last.start] : ""
        edits.push({ at: at, remove: 0, insert: [hotkeyLine(keys, commands[0].command, like)] })
    }
    return apply(file.lines, edits)
}

function remove(file, index) {
    const edit = removal(file.hotkeys[index])
    const blank = line => line !== undefined && line.trim() === ""
    // Between two blank lines, one goes too
    if (blank(file.lines[edit.at - 1]) && blank(file.lines[edit.at + edit.remove]))
        edit.remove++
    return apply(file.lines, [edit])
}

// Sets the shell, and the hotkey that pauses whkd with the command it runs; no hotkey removes both
function saveSettings(file, shell, pause, pauseHook) {
    const lines = [...file.lines]
    const values = { shell: shell, pause: pause.join(" + "), pause_hook: pause.length > 0 ? pauseHook : "" }
    let after = 0
    for (const name of ["shell", "pause", "pause_hook"]) {
        const at = lines.findIndex(line => new RegExp(`^\\s*\\.${name}\\s`).test(line))
        const line = `.${name} ${values[name]}`
        if (!values[name]) {
            if (at >= 0)
                lines.splice(at, 1)
        } else if (at >= 0) {
            lines[at] = line + commentOf(lines[at])
            after = at + 1
        } else {
            lines.splice(after, 0, line)
            after++
        }
    }
    return apply(lines, [])
}
