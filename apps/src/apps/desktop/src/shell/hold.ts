// ⌘(macOS) · Ctrl(그 밖)을 혼자 누르고 있는 시간을 센다. 1초에 AI 비서 아이콘이 떨리기 시작하고, 설정한 시간이 되면 비서가 나온다. 더 누르고 있으면 보이스 모드다.

export const WARM_MS = 1000

export type HoldPhase = 'none' | 'warm' | 'called' | 'voice'

/** 누르는 시간. `voiceMs` 가 null 이면 보이스 모드를 껐다 */
export interface HoldTimes {
  showMs: number
  voiceMs: number | null
}

/** 누른 시간이 어느 구간인가. `showMs` 가 1초보다 짧으면 떨림 없이 바로 나온다 */
export function phaseAt(ms: number, { showMs, voiceMs }: HoldTimes): HoldPhase {
  if (voiceMs !== null && ms >= showMs + voiceMs) return 'voice'
  if (ms >= showMs) return 'called'
  return ms >= Math.min(WARM_MS, showMs) ? 'warm' : 'none'
}

/** 말풍선의 마이크 둘레 고리가 찬 정도 (비서가 나올 때 0, 보이스 모드가 될 때 1) */
export function voiceRingAt(ms: number, { showMs, voiceMs }: HoldTimes): number {
  if (voiceMs === null || ms <= showMs) return 0
  return Math.min(1, (ms - showMs) / voiceMs)
}

/** 아이콘 둘레 고리가 찬 정도 (떨리기 시작할 때 0, 비서가 나올 때 1) */
export function ringAt(ms: number, showMs: number): number {
  const from = Math.min(WARM_MS, showMs)
  if (ms <= from || showMs <= from) return ms >= showMs ? 1 : 0
  return Math.min(1, (ms - from) / (showMs - from))
}

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'repeat'>

export function isHoldKey(e: Press, mac: boolean): boolean {
  if (e.repeat || e.altKey || e.shiftKey) return false
  return mac ? e.key === 'Meta' && !e.ctrlKey : e.key === 'Control' && !e.metaKey
}

export interface HoldSink {
  mac: () => boolean
  tick: (ms: number) => void
  release: (ms: number) => void
  /** 다른 키 · 마우스를 눌렀거나 창이 뒤로 갔다: 센 것을 버린다 */
  cancel: () => void
}

let started: number | null = null
let frame = 0
let sink: HoldSink | null = null

function stop(): number | null {
  if (started === null) return null
  const ms = performance.now() - started
  started = null
  cancelAnimationFrame(frame)
  return ms
}

export function holdDown(): void {
  if (started !== null || !sink) return
  started = performance.now()
  const loop = () => {
    if (started === null || !sink) return
    sink.tick(performance.now() - started)
    frame = requestAnimationFrame(loop)
  }
  frame = requestAnimationFrame(loop)
}

export function holdUp(): void {
  const ms = stop()
  if (ms !== null) sink?.release(ms)
}

export function holdCancel(): void {
  if (stop() !== null) sink?.cancel()
}

export function holdFromFrame(on: unknown, key: unknown): void {
  if (on === 'up') holdUp()
  else if (on !== 'down') holdCancel()
  else if (sink && key === (sink.mac() ? 'Meta' : 'Control')) holdDown()
}

/** 키보드를 듣지 않고 누름 · 뗌을 밖에서 받는다 (바탕화면의 비서: 데스크톱이 다른 앱을 쓰는 중의 키 상태를 알려 준다) */
export function holdSink(to: HoldSink): () => void {
  sink = to
  return () => {
    holdCancel()
    if (sink === to) sink = null
  }
}

export function watchHold(to: HoldSink): () => void {
  sink = to
  const down = (e: KeyboardEvent) => {
    if (isHoldKey(e, to.mac())) holdDown()
    else if (!e.repeat) holdCancel()
  }
  const up = (e: KeyboardEvent) => {
    if (e.key === 'Meta' || e.key === 'Control') holdUp()
  }
  const hidden = () => document.hidden && holdCancel()
  window.addEventListener('keydown', down, true)
  window.addEventListener('keyup', up, true)
  window.addEventListener('pointerdown', holdCancel, true)
  window.addEventListener('blur', holdCancel)
  document.addEventListener('visibilitychange', hidden)
  return () => {
    holdCancel()
    sink = null
    window.removeEventListener('keydown', down, true)
    window.removeEventListener('keyup', up, true)
    window.removeEventListener('pointerdown', holdCancel, true)
    window.removeEventListener('blur', holdCancel)
    document.removeEventListener('visibilitychange', hidden)
  }
}
