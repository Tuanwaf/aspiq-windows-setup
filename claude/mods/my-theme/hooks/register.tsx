import type { Register, ThemeSetArgs } from 'claude-code'

import { noteUserMessage, registerDashboard, startDashboard } from './dashboard'
import { makeColors } from './make-colors.js'

// ── Theme #1: Midnight Purple ─────────────────────────────────────────────
// Deep indigo night, lavender text, violet + aqua highlights.
const NAME = 'Midnight Purple'
const P = {
  bg: '#1a1626',
  bg2: '#231d33',
  text: '#e6e0f5',
  violet: '#b48cff',
  aqua: '#7fdbff',
  pink: '#ff7ac8',
  green: '#8be9a8',
  amber: '#f5d77a',
  red: '#ff6b81',
}

const { theme, problems } = makeColors({
  label: NAME,
  roles: { accent: P.violet, danger: P.red, success: P.green, warning: P.amber, pro: P.pink },
  only: 'dark',
  dark: {
    gray: {
      anchors: {
        'surface-0': '#16121f',
        'surface-1': '#1d182a',
        'surface-2': '#241e34',
        'surface-3': '#2a233c',
        'text-primary': '#ece6fa',
        'text-secondary': '#c9bfe3',
        'text-muted': '#a497c4',
      },
    },
  },
})

const LOOK: ThemeSetArgs = { colors: theme }

export const register: Register = (on, options) => {
  registerDashboard(on, options)

  // Desktop/mobile app look (the terminal ignores this part).
  on('session.start', async ($, e, next) => {
    const unpainted = problems.find(line => line.startsWith("Desktop won't paint"))
    if (unpainted !== undefined) $.ui.log(unpainted)
    await $.theme.set(LOOK)
    await startDashboard($)
    return next(e)
  })

  // Terminal: the powerline bar from ~/.claude/statusline.ps1, plus a live state dot.
  on('ui.render', { component: 'StatusLine' }, async ($, e, next) => {
    const { Box, Text } = $.ui.resolve(e)
    const working = e.props.isWorking
    if (!e.props.text) {
      return (
        <Box gap={1}>
          <Text color={P.bg} backgroundColor={P.violet} bold>{` ✦ ${NAME} `}</Text>
          <Text color={working ? P.amber : P.aqua}>{working ? '● thinking…' : '● ready'}</Text>
        </Box>
      )
    }
    // Escape codes may only live in props.text, so the dot is appended there.
    const dot = working ? '\x1b[38;2;245;215;122m ◐ working\x1b[0m' : '\x1b[38;2;139;233;168m ● idle\x1b[0m'
    return next({ ...e, props: { ...e.props, text: `${e.props.text}${dot}` } })
  })

  // Terminal: your own prompts in aqua with a pink arrow.
  on('ui.render', { component: 'UserMessage' }, ($, e, next) => {
    // Remember which transcript row holds each prompt, so a ranking card can scroll to it.
    if (e.props.origin.kind === 'composer') noteUserMessage(e.props.text, e.requestId)
    if (e.surface !== 'terminal' || e.props.origin.kind !== 'composer') return next(e)
    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box flexDirection="row">
        <Text color={P.pink} bold>{'❯ '}</Text>
        <Text color={P.aqua}>{e.props.text}</Text>
      </Box>
    )
  })

  // Terminal: code blocks framed in a violet box with a language label.
  on('ui.render', { component: 'CodeBlock' }, async ($, e, next) => {
    if (!e.props.isClosed) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    const lang = e.props.language || 'code'
    return (
      <Box flexDirection="column" borderStyle="round" borderColor={P.violet} paddingX={1}>
        <Text color={P.bg} backgroundColor={P.violet} bold>{` ${lang} `}</Text>
        {await next(e)}
      </Box>
    )
  })

  // Terminal: a shell-style hint in the empty prompt box.
  on('ui.render', { component: 'Placeholder' }, ($, e, next) =>
    next({ ...e, props: { ...e.props, text: '$ claude --build "something awesome"' } }))
}
