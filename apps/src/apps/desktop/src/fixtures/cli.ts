// 가짜 tting-os CLI (예시 자료 · E2E): 정해 둔 줄을 시간차로 흘린다
import { CallError } from '../api'
import { type CliEvent, type CliRun, isDangerous, parseCommand } from '../shell/cli'

const FAKE: Record<string, string[]> = {
  '--version': ['tting-os 0.1.0'],
  health: ['app: {"ok":true,"service":"app-server","version":"0.1.0"}', 'memory: {"ok":true,"service":"memory-server","version":"0.1.0"}'],
  paths: ['home      ~/.tting', 'config    ~/.tting/config.yml', 'workspace ~/.tting/workspaces'],
  doctor: ['{', '  "checks": [', '    { "name": "db", "ok": true },', '    { "name": "gh", "ok": false }', '  ]', '}'],
  sync: ['{', '  "projects": 3,', '  "pulled": 2', '}'],
}
const STEP_MS = 120
/** 멈춰야 끝나는 명령 */
const ENDLESS = 'mcp'
const LONG = /^call fixture\.lines '?\{"n":(\d+)\}'?$/

const fail = (code: string, message: string) => new CallError({ code, message })

export function fakeRun(id: string, opts: { line: string; stdin?: string; confirmed?: boolean }, onEvent: (e: CliEvent) => void): CliRun {
  const args = parseCommand(opts.line)
  if (!args) throw fail('invalid', 'the command is empty or has an unclosed quote')
  if (isDangerous(opts.line) && !opts.confirmed) throw fail('forbidden', 'this command needs confirmation')
  const key = args.join(' ')
  const timers: ReturnType<typeof setTimeout>[] = []
  let done = false
  const finish = (code: number | null, cancelled: boolean) => {
    if (done) return
    done = true
    timers.forEach(clearTimeout)
    onEvent({ kind: 'exit', id, code, cancelled })
  }
  const line = (stream: 'out' | 'err', text: string) => onEvent({ kind: 'line', id, stream, text })
  const long = Number(LONG.exec(key)?.[1] ?? 0)
  if (long) {
    timers.push(setTimeout(() => (Array.from({ length: long }, (_, i) => line('out', `line ${i + 1}`)), finish(0, false)), STEP_MS))
    return { id, cancel: () => finish(null, true) }
  }
  const out = FAKE[key] ?? [`[fixture] tting-os ${key}`, 'ok']
  if (opts.stdin) timers.push(setTimeout(() => line('err', `stdin received ${opts.stdin!.length} chars`), STEP_MS / 2))
  out.forEach((text, i) => timers.push(setTimeout(() => line('out', text), STEP_MS * (i + 1))))
  if (args[0] !== ENDLESS) timers.push(setTimeout(() => finish(args[0] === 'doctor' ? 1 : 0, false), STEP_MS * (out.length + 1)))
  return { id, cancel: () => finish(null, true) }
}
