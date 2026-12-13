// Settings → Tools: tting-os CLI 실행. Tauri 안에서는 cli_run (셸 없이, 줄마다 tting-os://cli 이벤트),
// 밖(예시 자료 · 브라우저)에서는 fixtures/cli 의 가짜 CLI. 위험 명령 목록은 src-tauri/src/cli.rs 와 같다.
import { inTauri } from '../api'

const DANGEROUS: string[][] = [
  ['vault', 'upload'],
  ['vault', 'sync'],
  ['vault', 'import-git'],
  ['kg', 'rebuild'],
  ['plugins', 'remove'],
  ['db', 'restore'],
]

/** 따옴표 · 역슬래시를 아는 낱말 나누기 (cli.rs split_line 과 같음). 틀리면 null */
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

/** 명령 줄 → 인자 (앞 `tting-os` 떼기). 비었거나 틀리면 null */
export function parseCommand(line: string): string[] | null {
  const a = splitLine(line)
  if (!a) return null
  if (a[0] === 'tting-os') a.shift()
  return a.length ? a : null
}

export function isDangerous(line: string): boolean {
  const args = parseCommand(line)
  if (!args) return false
  const words = args.filter((a) => !a.startsWith('-'))
  return DANGEROUS.some((d) => d.every((w, i) => words[i] === w))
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
  const off = await listen<CliEvent>('tting-os://cli', (ev) => {
    if (ev.payload.id !== id) return
    onEvent(ev.payload)
    if (ev.payload.kind === 'exit') off()
  })
  try {
    await invoke('cli_run', { id, line: opts.line, stdin: opts.stdin || null, confirmed: !!opts.confirmed })
  } catch (e) {
    off()
    throw new Error(String(e))
  }
  return { id, cancel: () => void invoke('cli_cancel', { id }) }
}
