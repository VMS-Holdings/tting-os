// 화면 이동 상태 (작은 저장소). go() 는 기록을 쌓고 back() (⌘[) · forward() (⌘]) 로 오간다.
import * as React from 'react'

export type ScreenId =
  | 'today'
  | 'tasks'
  | 'explorer'
  | 'note'
  | 'rooms'
  | 'graph'
  | 'trigger'
  | 'people'
  | 'mail'
  | 'help'
  | 'plugins'
  | 'plugin'
  | 'market'
  | 'settings'

export interface Route {
  screen: ScreenId
  /** rooms: 할 일 ref (`#T1001`) */
  task?: string
  run?: string
  session?: string
  seq?: number
  /** note: 받은 메모에서 강조할 ref */
  ref?: string
  date?: string
  /** tasks: 보기 · plugin: 플러그인 id · explorer: 폴더 id */
  key?: string
  doc?: string
  tab?: string
}

export interface ScreenProps {
  route: Route
  /** 지금 보이는 화면인지 (숨은 화면은 폴링 멈춤) */
  active: boolean
}

let route: Route = { screen: 'today' }
const history: Route[] = []
const future: Route[] = []
const subs = new Set<() => void>()
const emit = () => subs.forEach((f) => f())

let goSink: ((r: Route) => void) | null = null

/** 보기 칸 안: 이동은 셸이 하고(`go` 메시지), 칸은 셸이 보낸 경로만 따른다 */
export function routeViaShell(sink: (r: Route) => void): void {
  goSink = sink
}

export function followRoute(next: Route): void {
  if (JSON.stringify(next) === JSON.stringify(route)) return
  route = next
  emit()
}

export function go(to: Route): void {
  const next = moved(to)
  if (goSink) return goSink(next)
  if (JSON.stringify(next) === JSON.stringify(route)) return
  history.push(route)
  if (history.length > 50) history.shift()
  future.length = 0
  route = next
  syncHash()
  emit()
}

export function back(): void {
  const prev = history.pop()
  if (!prev) return
  future.push(route)
  route = prev
  syncHash()
  emit()
}

export function forward(): void {
  const next = future.pop()
  if (!next) return
  history.push(route)
  route = next
  syncHash()
  emit()
}

/** 뒤로 · 앞으로 갈 곳이 있는가 (heading 단추) */
export function useCanMove(): { back: boolean; forward: boolean } {
  useRoute()
  return { back: history.length > 0, forward: future.length > 0 }
}

const ROUTE_KEYS = ['task', 'run', 'session', 'seq', 'ref', 'date', 'key', 'doc', 'tab'] as const

export function toHash(r: Route): string {
  const q = new URLSearchParams()
  for (const k of ROUTE_KEYS) if (r[k] !== undefined) q.set(k, String(r[k]))
  const qs = q.toString()
  return `#/${r.screen}${qs ? `?${qs}` : ''}`
}

/** `#/<screen>?...` → Route. `#/quick` 은 빠른 패널 창, 모르면 null */
export function parseHash(hash: string): Route | 'quick' | null {
  const h = hash.replace(/^#?\/?/, '')
  if (!h) return null
  if (h === 'quick') return 'quick'
  const [screen, query] = h.split('?')
  const params: Record<string, unknown> = Object.fromEntries(new URLSearchParams(query ?? ''))
  if (typeof params.seq === 'string' && /^\d+$/.test(params.seq)) params.seq = Number(params.seq)
  return fromTarget({ screen, ...params })
}

/** 주소창 해시를 지금 화면에 맞춘다 (replaceState 라 hashchange 는 안 난다) */
function syncHash(): void {
  if (window.location.hash === '#/quick') return
  const h = toHash(route)
  if (window.location.hash !== h) window.history.replaceState(window.history.state, '', h)
}

/** 할 일 탭의 보드 보기 (`route.key`) */
export const BOARD_VIEW = 'window.board'

/** 도구를 연결하는 설정 화면 */
export const CONNECTIONS: Route = { screen: 'settings', tab: 'connections' }

/** 할 일로 가는 길은 이것 하나 */
export const taskRoute = (ref: string, run?: string): Route => ({ screen: 'rooms', task: ref, ...(run ? { run } : {}) })

export const peekRoute = (): Route => route

export function useRoute(): Route {
  return React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => subs.delete(f)
    },
    () => route,
  )
}

/** 서버가 준 route 객체(검색 결과 · 알림)를 화면 Route 로 */
export function fromTarget(t: unknown): Route | null {
  if (!t) return null
  if (typeof t === 'string') return baseOf(t.replace(/^#?\/?/, ''))
  const o = t as Record<string, unknown>
  const r = baseOf(typeof o.screen === 'string' ? o.screen : '')
  if (!r) return null
  for (const k of ['task', 'run', 'session', 'ref', 'date', 'key', 'doc', 'tab'] as const) {
    if (typeof o[k] === 'string') r[k] = o[k] as string
  }
  if (typeof o.seq === 'number') r.seq = o.seq
  return moved(r)
}

/** 설정에서 뺀 메뉴가 옮겨 간 곳 (옛 주소 `#/settings?tab=<id>` · 옛 알림) */
const MOVED_SETTINGS: Record<string, Route> = {
  plugins: { screen: 'plugins' },
  marketplace: { screen: 'market' },
  batch: { screen: 'trigger', tab: 'scheduler' },
}

const moved = (r: Route): Route => (r.screen === 'settings' && r.tab && MOVED_SETTINGS[r.tab] ? { ...MOVED_SETTINGS[r.tab]! } : r)

const SCREENS: ScreenId[] = ['today', 'tasks', 'explorer', 'note', 'rooms', 'graph', 'trigger', 'people', 'mail', 'help', 'plugins', 'plugin', 'market', 'settings']
/** 이름이 바뀌거나 다른 화면 안으로 들어간 화면 (예전 알림 · 해시) */
const MOVED: Record<string, Route> = {
  members: { screen: 'people' },
  board: { screen: 'tasks', key: BOARD_VIEW },
  docs: { screen: 'help', tab: 'docs' },
}
const isScreen = (s: string): s is ScreenId => (SCREENS as string[]).includes(s)
const baseOf = (s: string): Route | null => (MOVED[s] ? { ...MOVED[s] } : isScreen(s) ? { screen: s } : null)
