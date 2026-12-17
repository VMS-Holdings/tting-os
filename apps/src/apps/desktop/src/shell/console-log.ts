// 명령줄 화면의 콘솔 기록. 화면을 옮겨도 남고 앱을 끄면 사라진다.
import * as React from 'react'
import { errorText } from '../api'
import { type CliEvent, type CliRun, runCli } from './cli'

export interface LogLine {
  stream: 'out' | 'err'
  text: string
}

export interface LogRun {
  id: number
  command: string
  at: string
  lines: LogLine[]
  running: boolean
  code: number | null
  cancelled: boolean
  /** 시작하지 못한 까닭 */
  error?: string
}

interface Log {
  runs: LogRun[]
  /** 오래된 줄을 지웠다 */
  trimmed: boolean
}

/** 모든 명령을 합쳐 남기는 줄 수 */
export const MAX_LINES = 5000
/** 줄이 쏟아질 때 모아 그리는 간격 */
const FLUSH_MS = 40

let log: Log = { runs: [], trimmed: false }
let seq = 0
let current: CliRun | null = null
const subs = new Set<() => void>()
const set = (next: Log) => {
  log = next
  subs.forEach((f) => f())
}
const patch = (id: number, p: Partial<LogRun>) => set({ ...log, runs: log.runs.map((r) => (r.id === id ? { ...r, ...p } : r)) })

/** 오래된 줄부터 지워 `max` 줄만 남긴다. 줄이 모두 지워진 명령은 마지막 것만 남는다 */
export function trim(runs: LogRun[], max: number): { runs: LogRun[]; trimmed: boolean } {
  let over = runs.reduce((n, r) => n + r.lines.length, 0) - max
  if (over <= 0) return { runs, trimmed: false }
  const kept: LogRun[] = []
  runs.forEach((r, i) => {
    const cut = Math.min(Math.max(over, 0), r.lines.length)
    if (over > 0 && cut === r.lines.length && i < runs.length - 1) over -= cut
    else {
      kept.push(cut ? { ...r, lines: r.lines.slice(cut) } : r)
      over -= cut
    }
  })
  return { runs: kept, trimmed: true }
}

export const isRunning = (): boolean => log.runs.some((r) => r.running)

/** 하나씩만 돌린다. 도는 중이면 아무 일도 하지 않는다 */
export async function runInLog(command: string, opts: { stdin?: string; confirmed?: boolean } = {}): Promise<void> {
  if (isRunning()) return
  const id = ++seq
  const run: LogRun = { id, command, at: new Date().toISOString(), lines: [], running: true, code: null, cancelled: false }
  set({ ...log, runs: [...log.runs, run] })
  let waiting: LogLine[] = []
  let timer: ReturnType<typeof setTimeout> | undefined
  const flush = () => {
    clearTimeout(timer)
    timer = undefined
    const add = waiting
    waiting = []
    const t = trim(
      log.runs.map((r) => (r.id === id ? { ...r, lines: [...r.lines, ...add] } : r)),
      MAX_LINES,
    )
    set({ runs: t.runs, trimmed: log.trimmed || t.trimmed })
  }
  const onEvent = (e: CliEvent) => {
    if (e.kind === 'line') {
      waiting.push({ stream: e.stream, text: e.text })
      timer ??= setTimeout(flush, FLUSH_MS)
      return
    }
    flush()
    current = null
    patch(id, { running: false, code: e.code, cancelled: e.cancelled })
  }
  try {
    const started = await runCli({ line: command, ...opts }, onEvent)
    if (log.runs.some((r) => r.id === id && r.running)) current = started
  } catch (e) {
    patch(id, { running: false, error: errorText(e) })
  }
}

export const stopLog = (): void => current?.cancel()

/** 도는 명령은 남긴다 */
export const clearLog = (): void => set({ runs: log.runs.filter((r) => r.running), trimmed: false })

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}
export const useLog = (): Log => React.useSyncExternalStore(subscribe, () => log)
export const useLogRunning = (): boolean => React.useSyncExternalStore(subscribe, isRunning)
