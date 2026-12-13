// 가짜 tting-os CLI (예시 자료 · E2E): 정해 둔 줄을 시간차로 흘린다
import { type CliEvent, type CliRun, isDangerous, parseCommand } from '../shell/cli'


const FAKE: Record<string, string[]> = {
  '--version': ['tting-os 0.1.0'],
  status: ['app 서버     http://127.0.0.1:7990  ok  v0.1.0', 'memory 서버  http://127.0.0.1:7891  ok  v0.1.0'],
  doctor: ['✓ setup   ~/.tting', '✓ db      Postgres app · memory · kg', '✗ cli     gh 찾지 못함', '  → brew install gh && gh auth login'],
  'kg health': ['consistency 0.92 · completeness 0.81 · redundancy 0.07'],
}

export function fakeRun(id: string, opts: { line: string; stdin?: string; confirmed?: boolean }, onEvent: (e: CliEvent) => void): CliRun {
  const args = parseCommand(opts.line)
  if (!args) throw new Error('명령이 비었거나 따옴표가 닫히지 않았습니다')
  if (isDangerous(opts.line) && !opts.confirmed) throw new Error('위험 명령은 확인이 필요합니다')
  const key = args.join(' ')
  const out = FAKE[key] ?? [`[fixture] tting-os ${key}`, 'ok']
  const timers: ReturnType<typeof setTimeout>[] = []
  let done = false
  const finish = (code: number | null, cancelled: boolean) => {
    if (done) return
    done = true
    timers.forEach(clearTimeout)
    onEvent({ kind: 'exit', id, code, cancelled })
  }
  if (opts.stdin) timers.push(setTimeout(() => onEvent({ kind: 'line', id, stream: 'err', text: `stdin ${opts.stdin!.length}자 받음` }), 60))
  out.forEach((text, i) => timers.push(setTimeout(() => onEvent({ kind: 'line', id, stream: text.startsWith('✗') ? 'err' : 'out', text }), 120 + i * 120)))
  timers.push(setTimeout(() => finish(key === 'doctor' ? 1 : 0, false), 200 + out.length * 120))
  return { id, cancel: () => finish(null, true) }
}
