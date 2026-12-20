// 함께 묶인 tting-task-manager CLI 실행. Tauri 안에서는 cli_run (셸 없이, 줄마다 tting-task-manager://cli 이벤트),
// 밖(예시 자료 · 브라우저)에서는 fixtures/cli 의 가짜 CLI.
import { CallError, inTauri, type RpcError } from '../api'
import DANGER from './cli-danger.json'

const PROGRAM = 'tting-task-manager'
const OLD_PROGRAM = 'tting-os' // keep-legacy-name
const PROGRAMS = [PROGRAM, OLD_PROGRAM]
/** 값을 따로 받는 옵션. 명령 낱말로 세지 않는다 */
const VALUE_OPTIONS = ['--lang', '--path', '--resource']

/** 따옴표 · 역슬래시를 아는 낱말 나누기. 닫히지 않았으면 null */
export function splitLine(line: string): string[] | null {
  const out: string[] = []
  let cur = ''
  let has = false
  let quote: string | null = null
  for (let i = 0; i < line.length; i++) {
    const c = line[i]!
    if (quote) {
      if (c === quote) quote = null
      else if (quote === '"' && c === '\\') {
        if (i + 1 >= line.length) return null
        cur += line[++i]
      } else cur += c
    } else if (c === "'" || c === '"') {
      quote = c
      has = true
    } else if (c === '\\') {
      if (i + 1 >= line.length) return null
      cur += line[++i]
      has = true
    } else if (/\s/.test(c)) {
      if (has) out.push(cur)
      cur = ''
      has = false
    } else {
      cur += c
      has = true
    }
  }
  if (quote) return null
  if (has) out.push(cur)
  return out
}

/** 명령 줄 → 인자 (앞 `tting-task-manager` 떼기). 비었거나 틀리면 null */
export function parseCommand(line: string): string[] | null {
  const a = splitLine(line)
  if (!a) return null
  if (PROGRAMS.includes(a[0]!)) a.shift()
  return a.length ? a : null
}

export const isCli = (line: string): boolean => PROGRAMS.some((p) => line.trimStart().startsWith(`${p} `))

/** 명령에서 채울 자리 `<id>` 의 범위 */
export function blankIn(line: string): [number, number] | null {
  const m = /<[a-z_]+>/.exec(line)
  return m ? [m.index, m.index + m[0].length] : null
}

/** 위험 목록과 견줄 낱말: 옵션은 빼고, RPC 이름은 나누고, JSON 인자는 `action` 만 남긴다 */
function words(args: string[]): string[] {
  const out: string[] = []
  for (let i = 0; i < args.length; i++) {
    const a = args[i]!
    if (VALUE_OPTIONS.includes(a)) i++
    else if (a.startsWith('{')) {
      try {
        const { action } = JSON.parse(a) as { action?: unknown }
        if (typeof action === 'string') out.push(action)
      } catch {
        /* 틀린 JSON 은 CLI 가 거절한다 */
      }
    } else if (!a.startsWith('-')) out.push(...a.split('.').map((w) => w.replaceAll('-', '_')))
  }
  return out
}

/** 되돌리기 어려운 명령인가. 같은 목록으로 데스크톱 메인도 확인 없는 실행을 거절한다 */
export function isDangerous(line: string): boolean {
  const w = words(parseCommand(line) ?? [])
  return DANGER.some((d) => w.length >= d.length && d.every((x, i) => x === '*' || w[i] === x || w[i]!.startsWith(`${x}_`)))
}

export type CliEvent =
  | { kind: 'line'; id: string; stream: 'out' | 'err'; text: string }
  | { kind: 'exit'; id: string; code: number | null; cancelled: boolean }

export interface CliRun {
  id: string
  cancel: () => void
}

let seq = 0
const newId = () => `cli-${Date.now().toString(36)}-${++seq}`

/** 실행. 줄과 끝은 onEvent 로. 시작 못 하면 던진다. */
export async function runCli(
  opts: { line: string; stdin?: string; confirmed?: boolean },
  onEvent: (e: CliEvent) => void,
): Promise<CliRun> {
  const id = newId()
  if (!inTauri) return (await import('../fixtures/cli')).fakeRun(id, opts, onEvent)
  const [{ invoke }, { listen }] = await Promise.all([import('@tauri-apps/api/core'), import('@tauri-apps/api/event')])
  const off = await listen<CliEvent>('tting-task-manager://cli', (ev) => {
    if (ev.payload.id !== id) return
    onEvent(ev.payload)
    if (ev.payload.kind === 'exit') off()
  })
  try {
    await invoke('cli_run', { id, line: opts.line, stdin: opts.stdin || null, confirmed: !!opts.confirmed })
  } catch (e) {
    off()
    throw new CallError(e as RpcError)
  }
  return { id, cancel: () => void invoke('cli_cancel', { id }) }
}
