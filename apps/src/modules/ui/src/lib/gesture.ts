// 끌기 · 쓸기 계산 (바텀 시트 · 쓸어 여는 줄 · 당겨서 새로고침 · 키보드 높이). DOM 없이 숫자만 다룬다.

/** 이만큼 움직이기 전에는 누르기로 본다 (px) */
export const DRAG_SLOP = 8
/** 이보다 빠르면 던진 것으로 본다 (px/ms) */
export const FLICK_VELOCITY = 0.5
/** 놓을 때 속도로 이만큼 더 간 자리를 기준으로 고른다 (ms) */
const PROJECT_MS = 180
/** 속도는 마지막 이 시간 안의 표본으로 잰다 (ms) */
const VELOCITY_WINDOW_MS = 100
export const LONG_PRESS_MS = 500
/** 당겨서 새로고침이 걸리는 거리 (px) */
export const PULL_THRESHOLD = 64
const PULL_MAX = 120
const PULL_RESIST = 0.55
/** 화면 아래가 이보다 덜 가려지면 키보드가 아니라 브라우저 도구 막대로 본다 (px) */
const KEYBOARD_MIN = 80

export type SheetSnap = 'half' | 'full'
/** half 는 보이는 높이의 이 비율만큼 올라온다 */
export const SHEET_HALF = 0.5

/** 끝을 넘어 끌 때 점점 덜 따라오는 거리 */
export function rubberband(over: number, dim: number): number {
  if (over <= 0) return 0
  return (over * dim * 0.55) / (dim + over * 0.55)
}

export interface Sample {
  t: number
  v: number
}

/** 최근 표본으로 속도(px/ms). 표본이 모자라면 0 */
export function velocityOf(samples: readonly Sample[]): number {
  const last = samples[samples.length - 1]
  if (!last) return 0
  let first = last
  for (let i = samples.length - 1; i >= 0; i--) {
    const s = samples[i]!
    if (last.t - s.t > VELOCITY_WINDOW_MS) break
    first = s
  }
  const dt = last.t - first.t
  return dt > 0 ? (last.v - first.v) / dt : 0
}

/** 처음 움직인 방향. 아직 DRAG_SLOP 안이면 null */
export function axisIntent(dx: number, dy: number): 'x' | 'y' | null {
  if (Math.max(Math.abs(dx), Math.abs(dy)) < DRAG_SLOP) return null
  return Math.abs(dx) > Math.abs(dy) ? 'x' : 'y'
}

/** 시트가 각 자리에서 아래로 내려가 있는 거리 (0 = 다 올라옴) */
export function sheetOffsets(sheetH: number, viewH: number): Record<SheetSnap, number> {
  return { full: 0, half: Math.max(0, Math.round(sheetH - viewH * SHEET_HALF)) }
}

/** 끄는 중 시트 자리. 다 올라온 자리 위로는 저항을 준다 */
export function dragSheet(startOffset: number, dy: number, sheetH: number): number {
  const raw = startOffset + dy
  if (raw < 0) return -rubberband(-raw, sheetH)
  return Math.min(raw, sheetH)
}

/** 놓았을 때 갈 자리: 속도를 더한 자리에서 가장 가까운 snap, 가장 낮은 자리에서 아래로 던지면 닫기 */
export function releaseSheet(o: {
  offset: number
  velocity: number
  sheetH: number
  viewH: number
  snaps: readonly SheetSnap[]
  dismissible: boolean
}): SheetSnap | 'close' {
  const pts = sheetOffsets(o.sheetH, o.viewH)
  const projected = o.offset + o.velocity * PROJECT_MS
  let best: SheetSnap = o.snaps[0] ?? 'half'
  let dist = Infinity
  for (const s of o.snaps) {
    const d = Math.abs(pts[s] - projected)
    if (d < dist) {
      best = s
      dist = d
    }
  }
  if (!o.dismissible) return best
  const lowest = Math.max(...o.snaps.map((s) => pts[s]))
  if (o.velocity > FLICK_VELOCITY && o.offset >= lowest - DRAG_SLOP) return 'close'
  if (Math.abs(o.sheetH - projected) < dist) return 'close'
  return best
}

/** 쓸어 여는 줄의 자리 (음수 = 왼쪽으로 밀려 뒤 동작이 보임). 동작 폭을 넘으면 저항 */
export function dragSwipe(startOffset: number, dx: number, width: number): number {
  const raw = startOffset + dx
  if (raw > 0) return 0
  if (-raw > width) return -(width + rubberband(-raw - width, width))
  return raw
}

/** 놓았을 때 열지 닫을지: 던진 방향이 먼저, 아니면 절반을 넘었는지 */
export function releaseSwipe(o: { offset: number; velocity: number; width: number }): boolean {
  if (o.width <= 0) return false
  if (o.velocity < -FLICK_VELOCITY) return true
  if (o.velocity > FLICK_VELOCITY) return false
  return -o.offset > o.width / 2
}

/** 당긴 손가락 거리 → 내용이 내려온 거리 */
export function pullDistance(dy: number): number {
  if (dy <= 0) return 0
  const d = dy * PULL_RESIST
  return d <= PULL_MAX ? d : PULL_MAX + rubberband(d - PULL_MAX, PULL_THRESHOLD)
}

/** 0~1 (1 이면 놓을 때 새로고침) */
export function pullProgress(distance: number): number {
  return Math.max(0, Math.min(1, distance / PULL_THRESHOLD))
}

/** 화면 키보드가 가린 아래 높이 (visualViewport 기준). 작은 차이는 0 */
export function keyboardInset(innerHeight: number, vvHeight: number, vvOffsetTop: number): number {
  const inset = Math.round(innerHeight - vvHeight - vvOffsetTop)
  return inset >= KEYBOARD_MIN ? inset : 0
}
