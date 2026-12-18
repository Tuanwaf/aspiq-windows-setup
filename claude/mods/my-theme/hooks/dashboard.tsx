import { atom, read, update } from 'claude-code'
import type { Engine, Register } from 'claude-code'

import type { Live, PromptEntry, Specs } from '../types'

// Side dashboard in the fastfetch style: braille wolf on top, colored
// key/value rows, Claude usage, and a row of color dots, in a narrow card.
export const PANE = 'dashboard'
const TITLE = 'fastfetch'
const PANE_COLUMNS = 47

const C = {
  paneBg: '#100c19',
  cardBg: '#17121f',
  border: '#b48cff',
  text: '#cdd6f4',
  dim: '#7f849c',
  // fastfetch config colors
  rosewater: '#F5E0DC',
  flamingo: '#F2CDCD',
  pink: '#F5C2E7',
  peach: '#FAB387',
  yellow: '#F9E2AF',
  green: '#A6E3A1',
  teal: '#94E2D5',
  sky: '#89DCEB',
  sapphire: '#74C7EC',
  red: '#F38BA8',
  mauve: '#CBA6F7',
}

const specs = atom({ plugin: 'my-theme', key: 'specs' } as const, null, { shape: 'specs-3' })
const live = atom({ plugin: 'my-theme', key: 'live' } as const, null, { shape: 'live-1' })

// Wolf ASCII art by tnka, from SleepyCatHey/Ultimate-Win11-Setup (Fastfetch/ascii.txt), MIT License.
// Resampled to ~83% size (16 rows instead of 18); the original is kept below.
// Each line: [fastfetch color slot $1..$9, text].
const WOLF: Array<[number, string]> = [
  [1, '⠀⠀⠀⣠⣄⠀⠀⠀⠀⠀⠀⠀⠀⢀⡀'],
  [1, '⠀⠀⠀⣿⡏⢷⡀⠀⠀⠀⣠⣶⠾⠛⠁⡀'],
  [2, '⠀⠀⠀⠸⠇⠀⣉⣀⣴⠾⠋⣡⡴⠃⣰⡇'],
  [2, '⠀⠀⠀⣠⠶⠏⠉⠟⠁⣀⣾⣿⡗⢀⣿⠁'],
  [3, '⠀⠀⡼⠀⢠⡇⠀⠘⠻⢿⣿⠟⠁⢸⡏'],
  [3, '⠀⢠⣄⠀⠛⣶⣦⣤⠀⠀⠀⠀⠸⢿⣥⣀⣀'],
  [4, '⠀⢸⡿⠀⣴⠟⠋⠀⡀⠀⢶⣶⣤⠘⠻⣟⠋'],
  [4, '⣠⣮⡜⠀⠁⠀⢠⠄⠀⠀⠀⠾⣿⡀⠀⣿⣷⣄'],
  [5, '⠙⠿⣤⣤⣤⣞⣡⡴⠀⠀⠀⠀⠸⠏⠀⣿⣿⣿'],
  [5, '⠀⠀⠈⠉⢸⣿⣿⣿⣄⠀⠀⣰⣷⡄⠀⣿⣿⣿⡀'],
  [6, '⠀⠀⢀⣴⣿⣿⣿⣿⠟⠀⣼⢻⣿⣁⣾⠏⣿⣿'],
  [7, '⠀⠀⣾⣿⣿⡟⠋⠉⠐⠚⠵⠾⠚⢋⡁⠾⠿⠟'],
  [7, '⠀⠸⢿⣿⣿⠃⢀⣤⢠⣶⠀⠀⢰⠟⠁'],
  [8, '⠀⠀⠘⣿⣿⣠⠟⠻⡌⠻⡄⠀⠈'],
  [9, '⠀⠀⠀⠈⢿⡀'],
  [9, '⠀⠀⠀⠀⠈⠁'],
]
// Full-size original, if you want it back: swap it in for WOLF.
export const WOLF_FULL: Array<[number, string]> = [
  [1, '⠀⠀⠀⠀⣀⡀'],
  [1, '⠀⠀⠀⠀⣿⠙⣦⠀⠀⠀⠀⠀⠀⣀⣤⡶⠛⠁'],
  [2, '⠀⠀⠀⠀⢻⠀⠈⠳⠀⠀⣀⣴⡾⠛⠁⣠⠂⢠⠇'],
  [2, '⠀⠀⠀⠀⠈⢀⣀⠤⢤⡶⠟⠁⢀⣴⣟⠀⠀⣾'],
  [3, '⠀⠀⠀⠠⠞⠉⢁⠀⠉⠀⢀⣠⣾⣿⣏⠀⢠⡇'],
  [3, '⠀⠀⡰⠋⠀⢰⠃⠀⠀⠉⠛⠿⠿⠏⠁⠀⣸⠁'],
  [4, '⠀⠀⣄⠀⠀⠏⣤⣤⣀⡀⠀⠀⠀⠀⠀⠾⢯⣀'],
  [4, '⠀⠀⣻⠃⠀⣰⡿⠛⠁⠀⠀⠀⢤⣀⡀⠀⠺⣿⡟⠛⠁'],
  [5, '⠀⡠⠋⡤⠠⠋⠀⠀⢀⠐⠁⠀⠈⣙⢯⡃⠀⢈⡻⣦'],
  [5, '⢰⣷⠇⠀⠀⠀⢀⡠⠃⠀⠀⠀⠀⠈⠻⢯⡄⠀⢻⣿⣷'],
  [6, '⠀⠉⠲⣶⣶⢾⣉⣐⡚⠋⠀⠀⠀⠀⠀⠘⠀⠀⡎⣿⣿⡇'],
  [6, '⠀⠀⠀⠀⠀⣸⣿⣿⣿⣷⡄⠀⠀⢠⣿⣴⠀⠀⣿⣿⣿⣧'],
  [7, '⠀⠀⠀⢀⣴⣿⣿⣿⣿⣿⠇⠀⢠⠟⣿⠏⢀⣾⠟⢸⣿⡇'],
  [7, '⠀⠀⢠⣿⣿⣿⣿⠟⠘⠁⢠⠜⢉⣐⡥⠞⠋⢁⣴⣿⣿⠃'],
  [8, '⠀⠀⣾⢻⣿⣿⠃⠀⠀⡀⢀⡄⠁⠀⠀⢠⡾ᵇʸ ᵗⁿᵏᵃ⠁'],
  [8, '⠀⠀⠃⢸⣿⡇⠀⢠⣾⡇⢸⡇⠀⠀⠀⡞'],
  [9, '⠀⠀⠀⠈⢿⡇⡰⠋⠈⠙⠂⠙⠢'],
  [9, '⠀⠀⠀⠀⠈⢧'],
]
const SLOT = ['', C.rosewater, C.flamingo, C.pink, C.peach, C.yellow, C.green, C.teal, C.sky, C.sapphire]
const ART_W = Math.max(...WOLF.map(([, t]) => [...t].length))

const SPECS_PS =
  '$c=Get-CimInstance Win32_Processor|Select-Object -First 1;' +
  '$o=Get-CimInstance Win32_OperatingSystem;' +
  '$b=Get-CimInstance Win32_BaseBoard|Select-Object -First 1;' +
  "$d=Get-CimInstance Win32_LogicalDisk -Filter \"DeviceID='C:'\";" +
  "$g=(Get-CimInstance Win32_VideoController|Where-Object {$_.Name -notmatch 'Basic|Remote|Virtual'}|Select-Object -First 1).Name;" +
  '@{user=$env:USERNAME.ToLower();host=$env:COMPUTERNAME.ToLower();' +
  'cpu=$c.Name.Trim();cores=[int]$c.NumberOfCores;threads=[int]$c.NumberOfLogicalProcessors;' +
  'board=[string]$b.Product;diskTotalGb=[math]::Round($d.Size/1GB);diskUsedGb=[math]::Round(($d.Size-$d.FreeSpace)/1GB);' +
  'gpu=[string]$g;os=$o.Caption.Replace("Microsoft ","");ramGb=[math]::Round($o.TotalVisibleMemorySize/1MB,1)}|ConvertTo-Json -Compress'

const LIVE_PS =
  '$l=(Get-CimInstance Win32_Processor|Measure-Object LoadPercentage -Average).Average;' +
  '$o=Get-CimInstance Win32_OperatingSystem;' +
  '@{cpuLoad=[int]$l;uptimeH=[math]::Round(((Get-Date)-$o.LastBootUpTime).TotalHours,1);' +
  'ramUsedGb=[math]::Round(($o.TotalVisibleMemorySize-$o.FreePhysicalMemory)/1MB,1);' +
  'ramTotalGb=[math]::Round($o.TotalVisibleMemorySize/1MB,1)}|ConvertTo-Json -Compress'

const bar = (pct: number, width: number) => {
  const filled = Math.round((Math.max(0, Math.min(100, pct)) / 100) * width)
  return '▰'.repeat(filled) + '▱'.repeat(width - filled)
}
const heat = (pct: number) => (pct >= 80 ? C.red : pct >= 50 ? C.yellow : C.green)
const cut = (s: string, n: number) => (s.length > n ? s.slice(0, Math.max(1, n - 1)) + '…' : s)
const shortCpu = (s: string) =>
  s.replace(/\((R|TM)\)/gi, '').replace(/\s+\d+-Core Processor/i, '').replace(/\s+CPU.*$/i, '').trim()
const uptime = (h: number) => `${Math.floor(h)}h ${Math.round((h % 1) * 60)}m`
// Session timer: "1h 05m 09s" (hours only once there is one).
const elapsed = (ms: number) => {
  const t = Math.max(0, Math.floor(ms / 1000))
  const h = Math.floor(t / 3600)
  const m = Math.floor((t % 3600) / 60)
  const s = t % 60
  const p = (n: number) => String(n).padStart(2, '0')
  return h > 0 ? `${h}h ${p(m)}m ${p(s)}s` : `${m}m ${p(s)}s`
}
const tick = atom({ plugin: 'my-theme', key: 'tick' } as const, 0, { shape: 'tick-1' })
const kTok = (n: number) => (n >= 1_000_000 ? `${n / 1_000_000}M` : `${Math.round(n / 1000)}k`)

// ── Prompt leaderboard: every prompt you type is measured (tokens of its turn
// and its subagents, and how far the 5h / 7d limits moved), kept for 7 days in
// the mod's store across sessions, and the top 3 by tokens are shown.
const WEEK_MS = 7 * 24 * 3600 * 1000
const STORE_KEY = 'prompt-board'
const board = atom({ plugin: 'my-theme', key: 'board' } as const, [], { shape: 'board-1' })

// Prompt text -> the transcript row that shows it (filled as rows are drawn).
const normalize = (t: string) => t.replace(/\s+/g, ' ').trim()
const msgIds = new Map<string, string>()
export function noteUserMessage(text: string, requestId: string) {
  msgIds.set(normalize(text), requestId)
}

type Active = { entry: PromptEntry; turnId: string; before: { d5?: number; d7?: number } }
let pendingText: string | null = null
let active: Active | null = null

async function limitsNow($: Engine) {
  const { rateLimits } = await $.session.usage()
  const pick = (k: string) => rateLimits.find(r => r.kind === k)?.percentUsed
  return { d5: pick('five_hour'), d7: pick('seven_day') }
}
const sumTokens = (u?: { input_tokens: number; output_tokens: number; cache_read_input_tokens: number; cache_creation_input_tokens: number }) =>
  u ? u.input_tokens + u.output_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens : 0
// New tokens only: what the cache did not already hold.
const freshTokens = (u?: { input_tokens: number; output_tokens: number; cache_creation_input_tokens: number }) =>
  u ? u.input_tokens + u.output_tokens + u.cache_creation_input_tokens : 0

// Entries saved by the first version have no numeric time: give them `now`.
async function readStored($: Engine, now: number): Promise<PromptEntry[]> {
  const raw = ((await $.store.get(STORE_KEY)) as PromptEntry[] | undefined) ?? []
  return raw.map(p => (typeof p.at === 'number' ? p : { ...p, at: now }))
}

async function saveEntry($: Engine, entry: PromptEntry) {
  const now = await $.clock.now()
  const stored = await readStored($, now)
  const next = [...stored.filter(p => p.id !== entry.id && p.at >= now - WEEK_MS), entry]
    .sort((a, b) => b.tokens - a.tokens)
    .slice(0, 300)
  await $.store.set(STORE_KEY, next)
  await update($, board, () => next)
}

async function loadBoard($: Engine) {
  const now = await $.clock.now()
  const stored = (await readStored($, now)).filter(p => p.at >= now - WEEK_MS).sort((a, b) => b.tokens - a.tokens)
  await $.store.set(STORE_KEY, stored)
  await update($, board, () => stored)
}

const whenLabel = (at: number, now: number) => {
  const d = new Date(at)
  const hm = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  return new Date(now).toDateString() === d.toDateString() ? hm : `${d.getMonth() + 1}/${d.getDate()} ${hm}`
}
const kNum = (n: number) =>
  n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1)}M` : n >= 1000 ? `${Math.round(n / 1000)}k` : `${n}`
// gold, silver, bronze
const MEDAL = ['#FFD166', '#C9D1D9', '#CD7F32']
const pct = (v: number | null) => (v === null ? '–' : `${v.toFixed(1)}%`)

// Transparent: the terminal's own background shows, the same as the dock's top row.
// rows: kept tiny for the moment it may sit inline before it hides itself.
const OPEN = { id: PANE, title: TITLE, backgroundColor: 'transparent', columns: PANE_COLUMNS, rows: 1 } as const

// Too narrow to dock: close the pane and reopen it from a timer. An open nobody
// asked for waits undrawn on a narrow terminal and appears by itself once the
// window is wide enough to dock it again.
let hiding = false
function hideUntilWide($: Engine) {
  if (hiding) return
  hiding = true
  $.clock.after(0, async () => {
    try {
      await $.ui.close({ id: PANE })
      // Waits undrawn until the window is 110+ columns (144 if /dash was never typed).
      await $.ui.open(OPEN)
    } catch (err) {
      $.ui.log(`dash hide: ${String(err)}`)
    } finally {
      hiding = false
    }
  })
}

// Called from the mod's single session.start hook in register.tsx.
export async function startDashboard($: Engine) {
  await $.command.register({ name: 'dash', description: 'Open the fastfetch side panel' })
  void $.ui.open(OPEN)
  void loadBoard($)

  const ps = (script: string) =>
    $.process.run(['powershell', '-NoProfile', '-NonInteractive', '-Command', script])

  void (async () => {
    try {
      const r = await ps(SPECS_PS)
      if (r.exitCode === 0) await update($, specs, () => JSON.parse(r.stdout) as Specs)
    } catch (err) {
      $.ui.log(`dash specs: ${String(err)}`)
    }
  })()

  const poll = async () => {
    try {
      const r = await ps(LIVE_PS)
      if (r.exitCode === 0) {
        const v = JSON.parse(r.stdout) as Omit<Live, 'at'>
        const at = await $.clock.now()
        await update($, live, () => ({ ...v, at }))
      }
    } catch (err) {
      $.ui.log(`dash live: ${String(err)}`)
    }
  }
  void poll()
  $.clock.every(10_000, poll)
  // Once a second: redraws only the pane (it reads `tick`), for the session timer's seconds.
  $.clock.every(1_000, async () => {
    await update($, tick, n => n + 1)
  })
}

export const registerDashboard: Register = on => {
  on('command.run', { command: 'dash' }, async ($, e) => {
    const r = await $.ui.open(OPEN)
    if (!e.presentation.isFullscreen || e.presentation.columns < 110) {
      return { text: 'The window is too narrow for the side panel; it will appear once the window is at least 110 columns wide.' }
    }
    return { text: r.isPlaced ? 'fastfetch panel opened.' : `fastfetch panel waiting: ${r.reason}` }
  })

  // Remember the text of a prompt you typed, for the turn it starts.
  on('prompt.submit', async ($, e, next) => {
    const r = await next(e)
    if (e.origin?.kind === 'composer' && e.text.trim() && !e.text.trim().startsWith('/')) {
      pendingText = e.text.replace(/\s+/g, ' ').trim()
    }
    return r
  })

  on('turn.start', async ($, e, next) => {
    const r = await next(e)
    if (e.agentId === undefined && pendingText !== null) {
      const text = pendingText
      pendingText = null
      const before = await limitsNow($)
      const at = await $.clock.now()
      const session = await $.session.id()
      active = {
        turnId: e.turnId,
        before,
        entry: { id: e.turnId, text, at, session, tokens: 0, fresh: 0, d5: null, d7: null },
      }
    }
    return r
  })

  on('turn.complete', async ($, e, next) => {
    const r = await next(e)
    if (!active) return r
    if (e.agentId !== undefined) {
      // A subagent's run while your prompt is going: its tokens count toward it.
      active.entry.tokens += sumTokens(e.usage)
      active.entry.fresh = (active.entry.fresh ?? 0) + freshTokens(e.usage)
      return r
    }
    if (e.turnId === active.turnId) {
      const done = active
      active = null
      const after = await limitsNow($)
      const delta = (a?: number, b?: number) =>
        a === undefined || b === undefined || b < a ? null : Math.round((b - a) * 10) / 10
      const entry: PromptEntry = {
        ...done.entry,
        msgId: msgIds.get(done.entry.text),
        tokens: done.entry.tokens + sumTokens(e.usage),
        fresh: (done.entry.fresh ?? 0) + freshTokens(e.usage),
        d5: delta(done.before.d5, after.d5),
        d7: delta(done.before.d7, after.d7),
      }
      try {
        await saveEntry($, entry)
      } catch (err) {
        $.ui.log(`leaderboard: ${String(err)}`)
      }
    }
    return r
  })

  on('session.measure', async ($, e, next) => {
    $.ui.invalidate('ui.render')
    return next(e)
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Text, Button } = $.ui.resolve(e)
    const s = await read($, specs)
    const l = await read($, live)
    await read($, tick) // subscribes the pane to the 1s tick
    const usage = await $.session.usage()
    const now = await $.clock.now()
    // Narrow window: the panel would sit in a strip above the prompt. Hide it
    // instead; it comes back by itself once the window is wide enough to dock.
    if (e.props.placement === 'inline') {
      hideUntilWide($)
      return <Box />
    }

    // Per session: only prompts sent in this session (a new tab or /clear starts empty).
    const sid = await $.session.id()
    const top = (await read($, board)).filter(p => p.session === sid).slice(0, 3)

    const inner = Math.max(16, (e.props.bodyColumns ?? PANE_COLUMNS) - 4)
    // Stacked: wolf on top, info under it.
    const showArt = inner >= ART_W
    const infoW = inner
    const infoRows = 8 + 2 + usage.rateLimits.length // + a blank row above each header
    const boardRows = 2 + Math.max(1, top.length * 4)
    const contentRows = 2 + (showArt ? WOLF.length : 0) + infoRows + boardRows
    // Stretch to the panel's full height only when everything fits; otherwise let it scroll.
    const room = e.props.scroll?.bodyRows
    const height = room !== undefined && room >= contentRows ? room : undefined
    const val = infoW - 3 // icon + two spaces
    // limit row: icon(3) + "5h "(3) + bar + " 100%"(5)
    // limit bars run to the right edge; the percent is padded so both bars end in the same column
    const limitBarW = Math.max(4, infoW - 3 - 3 - 5)
    const artPad = ' '.repeat(Math.max(0, Math.floor((inner - ART_W) / 2)))

    // fastfetch row: colored icon, then the value
    const Row = ({ icon, color, children }: { icon: string; color: string; children: unknown }) => (
      <Box flexDirection="row">
        <Text color={color} bold>{`${icon}  `}</Text>
        {children as never}
      </Box>
    )
    const V = ({ t, c }: { t: string; c?: string }) => <Text color={c ?? C.text}>{cut(t, val)}</Text>
    // Named separator: "⊞ system ─────────"
    const Header = ({ icon, label, color }: { icon: string; label: string; color: string }) => (
      <Box flexDirection="row" marginTop={1}>
        <Text color={color} bold>{`${icon} ${label} `}</Text>
        <Text color={C.dim}>{'─'.repeat(Math.max(0, infoW - label.length - 3))}</Text>
      </Box>
    )

    const ctx = usage.context
    const ctxPct = ctx.percent ?? (ctx.tokens !== undefined ? Math.round((100 * ctx.tokens) / ctx.window) : undefined)
    const memPct = l ? Math.round((l.ramUsedGb / l.ramTotalGb) * 100) : 0
    const diskPct = s && s.diskTotalGb ? Math.round((s.diskUsedGb / s.diskTotalGb) * 100) : 0

    // No background of its own: the terminal's shows, the same as the top row.
    const art = showArt ? (
      <Box flexDirection="column">
        {WOLF.map(([slot, t]) => <Text color={SLOT[slot]}>{artPad + t}</Text>)}
      </Box>
    ) : null

    const info = (
      <Box flexDirection="column" width={infoW}>
        <Header icon="⊞" label="System Info" color={C.sky} />

        {s ? (
          <>
            <Row icon="⊞" color={C.sky}><V t={s.os} /></Row>
            <Row icon="▣" color={C.pink}><V t={`${shortCpu(s.cpu)} (${s.threads})`} /></Row>
            <Row icon="◈" color={C.mauve}><V t={s.gpu || 'n/a'} /></Row>
          </>
        ) : (
          <Text color={C.dim}>fetching…</Text>
        )}
        {l ? (
          <>
            <Row icon="≡" color={C.green}>
              <Text color={C.text}>{`${l.ramUsedGb} / ${l.ramTotalGb} GiB `}</Text>
              <Text color={heat(memPct)}>{`(${memPct}%)`}</Text>
            </Row>
          </>
        ) : null}
        <Row icon="◷" color={C.yellow}>
          <Text color={C.text}>{'session '}</Text>
          <Text color={C.yellow}>{elapsed(now - usage.startedAt)}</Text>
        </Row>

        <Header icon="✦" label="Claude Usage" color={C.mauve} />
        <Row icon="✦" color={C.mauve}>
          <Text color={C.text}>{'ctx '}</Text>
          {ctxPct !== undefined ? <Text color={heat(ctxPct)}>{`${ctxPct}% `}</Text> : null}
          <Text color={C.dim}>{ctx.tokens !== undefined ? `${kTok(ctx.tokens)}/${kTok(ctx.window)}` : `${kTok(ctx.window)} window`}</Text>
        </Row>
        {usage.rateLimits.map(r => (
          <Row icon="◷" color={C.sapphire}>
            <Text color={C.text}>{`${r.kind === 'five_hour' ? '5h' : r.kind === 'seven_day' ? '7d' : cut(r.kind, 2)} `}</Text>
            <Text color={heat(r.percentUsed)}>{bar(r.percentUsed, limitBarW)}</Text>
            <Text color={heat(r.percentUsed)}>{`${Math.round(r.percentUsed)}%`.padStart(5)}</Text>
          </Row>
        ))}
      </Box>
    )

    // No background of its own: the terminal's shows, the same as the top row.
    return (
      <Box flexDirection="column" borderStyle="round" borderColor={C.border} paddingX={1} height={height}>
        {art}
        {info}

        {/* top 3 prompts of the last 7 days, by tokens, each in a medal-colored card */}
        <Box flexDirection="column">
          <Header icon="♛" label="Prompts Usage Ranking" color={MEDAL[0]} />
          {top.length === 0 ? (
            <Text color={C.dim}>{cut('no prompts measured yet', infoW)}</Text>
          ) : (
            top.map((p, i) => {
              const medal = MEDAL[i]
              const boxW = infoW - 1 // the terminal keeps one column left of a Button for its focus bar
              const cardW = boxW - 4 // border + padding
              const when = whenLabel(p.at, now)
              const room = Math.max(4, cardW - 3 - when.length - 1) // "1 " + quotes, time at right
              const quoted = p.text.length + 2 > room ? `"${p.text.slice(0, Math.max(1, room - 5))}..."` : `"${p.text}"`
              // Click (or Tab + Enter) scrolls the chat to that prompt.
              const jump = async () => {
                const id = p.msgId ?? msgIds.get(p.text)
                if (!id) {
                  $.ui.toast('That prompt is not in the loaded part of the chat.')
                  return
                }
                const r = await $.ui.scroll({ to: { requestId: id }, block: 'start' })
                if (r.deny) $.ui.toast(`Could not jump there: ${r.deny}`)
              }
              return (
                <Button key={`rank-${p.id}`} label={`Jump to prompt ${i + 1}`} plain onPress={() => void jump()}>
                <Box flexDirection="column" borderStyle="round" borderColor={medal} paddingX={1} width={boxW}>
                  <Box flexDirection="row" justifyContent="space-between">
                    <Box flexDirection="row">
                      <Text color={medal} bold>{`${i + 1} `}</Text>
                      <Text color={C.text}>{quoted}</Text>
                    </Box>
                    <Text color={C.dim}>{when}</Text>
                  </Box>
                  <Box flexDirection="row">
                    <Text color={C.mauve}>{`${kNum(p.tokens)} tok`}</Text>
                    {p.fresh !== undefined ? <Text color={C.green}>{` (${kNum(p.fresh)} new)`}</Text> : null}
                    <Text color={C.sapphire}>{`  5h ${pct(p.d5)}`}</Text>
                    <Text color={C.teal}>{`  7d ${pct(p.d7)}`}</Text>
                  </Box>
                </Box>
                </Button>
              )
            })
          )}
        </Box>
      </Box>
    )
  })
}
