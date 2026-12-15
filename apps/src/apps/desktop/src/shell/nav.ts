// 화면 이동 상태 (작은 저장소). go() 는 기록을 쌓고 back() (⌘[) 으로 돌아간다.
import * as React from 'react'

export type ScreenId =
  | 'today'
  | 'tasks'
  | 'board'
  | 'note'
  | 'rooms'
  | 'graph'
  | 'trigger'
  | 'people'
  | 'mail'
  | 'help'
  | 'docs'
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

export function go(next: Route): void {
  if (goSink) return goSink(next)
  if (JSON.stringify(next) === JSON.stringify(route)) return
  history.push(route)
  if (history.length > 50) history.shift()
  route = next
  syncHash()
  emit()
}

export function back(): void {
  const prev = history.pop()
  if (!prev) return
  route = prev
  syncHash()
  emit()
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

/** 도구를 연결하는 설정 화면 */
export const CONNECTIONS: Route = { screen: 'settings', tab: 'connections' }

/** 할 일로 가는 길은 이것 하나 */
export const taskRoute = (ref: string, run?: string): Route => ({ screen: 'rooms', task: ref, ...(run ? { run } : {}) })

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
  if (typeof t === 'string') {
    const s = screenOf(t.replace(/^#?\/?/, ''))
    return s ? { screen: s } : null
  }
  const o = t as Record<string, unknown>
  const screen = screenOf(typeof o.screen === 'string' ? o.screen : '')
  if (!screen) return null
  const r: Route = { screen }
  for (const k of ['task', 'run', 'session', 'ref', 'date', 'key', 'doc', 'tab'] as const) {
    if (typeof o[k] === 'string') r[k] = o[k] as string
  }
  if (typeof o.seq === 'number') r.seq = o.seq
  return r
}

const SCREENS: ScreenId[] = ['today', 'tasks', 'board', 'note', 'rooms', 'graph', 'trigger', 'people', 'mail', 'help', 'docs', 'plugins', 'plugin', 'market', 'settings']
/** 이름이 바뀐 화면 (예전 알림 · 해시) */
const RENAMED: Record<string, ScreenId> = { members: 'people' }
const isScreen = (s: string): s is ScreenId => (SCREENS as string[]).includes(s)
const screenOf = (s: string): ScreenId | null => RENAMED[s] ?? (isScreen(s) ? s : null)
