// Ctrl 만 짧게 두 번 누르면 AI 비서가 글 입력으로 나온다 (설정 `assistant.call.enabled`).
import type { HoldOn } from './desk'

/** 부르는 키. macOS 도 같다 (⌘ 두 번은 Siri 가 쓴다) */
const HOLD_KEY = 'Control'
/** 이보다 길게 누르면 한 번 누름으로 치지 않는다 */
export const TAP_MS = 350
/** 첫 누름을 뗀 뒤 이 안에 다시 눌러야 두 번이다 */
export const TAP_GAP_MS = 400

/** 짧게 두 번 누른 것을 센다. 길게 누르거나 끊기면 처음부터 */
export function doubleTap() {
  let downAt: number | null = null
  let lastUp: number | null = null
  return {
    down(now: number) {
      downAt = now
    },
    up(ms: number, now: number): boolean {
      const down = downAt ?? now - ms
      downAt = null
      if (ms > TAP_MS) {
        lastUp = null
        return false
      }
      const twice = lastUp !== null && down - lastUp <= TAP_GAP_MS
      lastUp = twice ? null : now
      return twice
    },
    cancel() {
      downAt = null
      lastUp = null
    },
  }
}

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'repeat'>

export function isHoldKey(e: Press): boolean {
  return e.key === HOLD_KEY && !e.repeat && !e.altKey && !e.shiftKey && !e.metaKey
}

export interface HoldSink {
  on: () => boolean
  twice: () => void
}

let started: number | null = null
let sink: HoldSink | null = null
const taps = doubleTap()

export function holdDown(): void {
  if (started !== null || !sink?.on()) return
  started = performance.now()
  taps.down(started)
}

export function holdUp(): void {
  if (started === null) return
  const now = performance.now()
  const ms = now - started
  started = null
  if (taps.up(ms, now)) sink?.twice()
}

/** 다른 키 · 마우스를 눌렀거나 창이 뒤로 갔다: 센 것을 버린다 */
export function holdCancel(): void {
  started = null
  taps.cancel()
}

export function holdFromFrame(on: unknown, key: unknown): void {
  if (on === 'up') holdUp()
  else if (on !== 'down') holdCancel()
  else if (key === HOLD_KEY) holdDown()
}

/** 데스크톱이 앱 창에 알린 누름. 두 번째면 부르고 true */
export function holdFromDesk(on: HoldOn, ms: number): boolean {
  if (on === 'cancel' || !sink?.on()) {
    holdCancel()
    return false
  }
  if (on === 'down') taps.down(performance.now())
  else if (taps.up(ms, performance.now())) {
    sink.twice()
    return true
  }
  return false
}

export function watchHold(to: HoldSink): () => void {
  sink = to
  const down = (e: KeyboardEvent) => {
    if (isHoldKey(e)) holdDown()
    else if (!e.repeat) holdCancel()
  }
  const up = (e: KeyboardEvent) => {
    if (e.key === HOLD_KEY) holdUp()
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
