// 앱 전체 확대 · 축소 단계 계산과 저장 (순수 함수). 화면에 거는 일은 zoom-app.ts.
// 앱 전체 확대 · 축소 (⌘+ · ⌘- · ⌘0, Windows · Linux 는 Ctrl). WKWebView 에는 기본 확대 키가 없어 셸이 직접 받는다.
// Tauri 에서는 webview zoom(setZoom), 브라우저(고정 자료 · 시험)에서는 CSS zoom 으로 같은 단계를 보인다.
// 단계는 localStorage 에 둔다: 동기로 읽혀 첫 그림 전에 걸 수 있고, 같은 출처인 빠른 대화 창과 storage 이벤트로 함께 바뀐다.

export const ZOOM_STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2] as const
export const ZOOM_MIN = 0.5
export const ZOOM_MAX = 2
export const ZOOM_KEY = 'tting-task-manager.zoom'
const EPS = 1e-6

export type ZoomAction = 'in' | 'out' | 'reset'

export const clampZoom = (z: number): number => (Number.isFinite(z) ? Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) : 1)

/** 지금보다 큰 첫 단계. 끝이면 끝 */
export function stepUp(z: number): number {
  return ZOOM_STEPS.find((s) => s > z + EPS) ?? ZOOM_MAX
}

/** 지금보다 작은 마지막 단계. 처음이면 처음 */
export function stepDown(z: number): number {
  return [...ZOOM_STEPS].reverse().find((s) => s < z - EPS) ?? ZOOM_MIN
}

export function nextZoom(z: number, a: ZoomAction): number {
  return a === 'reset' ? 1 : a === 'in' ? stepUp(z) : stepDown(z)
}

export const zoomPct = (z: number): number => Math.round(z * 100)

type Press = Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>

/** 확대 키인가. ⌘ 또는 Ctrl 하나만(⌥ 없이). 자판 배열이 달라도 되게 글자와 물리 키를 둘 다 본다 */
export function zoomAction(e: Press): ZoomAction | null {
  if (!(e.metaKey || e.ctrlKey) || e.altKey) return null
  if (e.key === '=' || e.key === '+' || e.code === 'Equal' || e.code === 'NumpadAdd') return 'in'
  if (e.key === '-' || e.key === '_' || e.code === 'Minus' || e.code === 'NumpadSubtract') return 'out'
  if (e.key === '0' || e.code === 'Digit0' || e.code === 'Numpad0') return 'reset'
  return null
}

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

export function loadZoom(s: Store): number {
  try {
    const raw = s.getItem(ZOOM_KEY)
    const z = raw === null || raw.trim() === '' ? NaN : Number(raw)
    return Number.isFinite(z) && z > 0 ? clampZoom(z) : 1
  } catch {
    return 1
  }
}

export function saveZoom(s: Store, z: number): void {
  try {
    if (z === 1) s.removeItem(ZOOM_KEY)
    else s.setItem(ZOOM_KEY, String(z))
  } catch {
    // 저장소를 못 쓰면 이번 실행에서만 유지한다
  }
}
