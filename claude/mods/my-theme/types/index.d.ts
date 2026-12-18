export type Specs = {
  user: string
  host: string
  cpu: string
  cores: number
  threads: number
  gpu: string
  os: string
  ramGb: number
  board: string
  diskUsedGb: number
  diskTotalGb: number
}

export type Live = {
  cpuLoad: number
  uptimeH: number
  ramUsedGb: number
  ramTotalGb: number
  at: number
}

export type PromptEntry = {
  id: string
  text: string
  at: number // when the prompt was sent, ms
  session?: string // the Claude Code session it was sent in
  msgId?: string // the transcript row (UserMessage requestId) that holds it
  tokens: number // all tokens the turn (and its subagents) used
  fresh?: number // of those, new tokens: input + output + cache writes (no cache reads)
  d5: number | null // five-hour limit points used, null if unknown/reset
  d7: number | null // seven-day limit points used
}

declare module 'claude-code' {
  interface PluginState {
    'my-theme': {
      specs: Shaped<Specs | null>
      live: Shaped<Live | null>
      board: Shaped<PromptEntry[]>
      tick: Shaped<number>
    }
  }
}
