// 화면 이동 상태 (작은 저장소). go() 는 기록을 쌓고 back() (⌘[) · forward() (⌘]) 로 오간다.
import * as React from 'react'

export type ScreenId =
  | 'today'
  | 'tasks'
  | 'explorer'
  | 'disk'
  | 'notepad'
  | 'doc'
  | 'sheet'
  | 'slide'
  | 'note'
  | 'rooms'
  | 'chats'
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
  /** tasks: 보기 · plugin: 플러그인 id · explorer: 폴더 id · disk 와 파일 앱(notepad · doc · sheet · slide): 내준 폴더의 경로 · 설정의 스킬: 연 스킬 · MCP 서버 */
  key?: string
  /** help: 문서 id · disk: 내준 폴더 아래 자리 · 파일 앱: 그 폴더 아래 파일 · 설정의 스킬: `usage` 면 사용 기록, `setup` 이면 「CLI 에 설치」 창 */
  doc?: string
  tab?: string
  /** rooms: 오른쪽 칸에 연 결과물 id (`preview.list` 의 id) */
  out?: string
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

/** 기록을 쌓지 않고 자리만 바꾼다 (잘못 든 주소를 제자리로 옮길 때. 뒤로 가도 그 주소로 돌아가지 않는다) */
export function replace(to: Route): void {
  const next = moved(to)
  if (goSink) return goSink(next)
  if (JSON.stringify(next) === JSON.stringify(route)) return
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

const ROUTE_KEYS = ['task', 'run', 'session', 'seq', 'ref', 'date', 'key', 'doc', 'tab', 'out'] as const

export function toHash(r: Route): string {
  const q = new URLSearchParams()
  for (const k of ROUTE_KEYS) if (r[k] !== undefined) q.set(k, String(r[k]))
  const qs = q.toString()
  return `#/${r.screen}${qs ? `?${qs}` : ''}`
}

/** `#/<screen>?...` → Route. `#/quick` 은 빠른 패널 창, 모르면 null */
export function parseHash(hash: string): Route | 'quick' | 'desk' | null {
  const h = hash.replace(/^#?\/?/, '')
  if (!h) return null
  if (h === 'quick' || h === 'desk') return h
  const [screen, query] = h.split('?')
  const params: Record<string, unknown> = Object.fromEntries(new URLSearchParams(query ?? ''))
  if (typeof params.seq === 'string' && /^\d+$/.test(params.seq)) params.seq = Number(params.seq)
  return fromTarget({ screen, ...params })
}

/** 주소창 해시를 지금 화면에 맞춘다 (replaceState 라 hashchange 는 안 난다) */
function syncHash(): void {
  if (window.location.hash === '#/quick' || window.location.hash === '#/desk') return
  const h = toHash(route)
  if (window.location.hash !== h) window.history.replaceState(window.history.state, '', h)
}

/** 할 일 탭의 보드 보기 (`route.key`) */
export const BOARD_VIEW = 'window.board'

/** 도구를 연결하는 설정 화면 */
export const CONNECTIONS: Route = { screen: 'settings', tab: 'connections' }

/** 설정 → 스킬의 「CLI 에 설치」 창 */
export const CLI_SETUP: Route = { screen: 'settings', tab: 'skills', doc: 'setup' }

/** 할 일로 가는 길은 이것 하나 */
export const taskRoute = (ref: string, run?: string): Route => ({ screen: 'rooms', task: ref, ...(run ? { run } : {}) })

/** 할 일 방 오른쪽 칸에 결과물 열기 */
export const outputRoute = (ref: string, out: string): Route => ({ screen: 'rooms', task: ref, out })

export const chatRoute = (session: string, seq?: number): Route => ({ screen: 'chats', session, ...(seq === undefined ? {} : { seq }) })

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
  for (const k of ['task', 'run', 'session', 'ref', 'date', 'key', 'doc', 'tab', 'out'] as const) {
    // 다른 화면 안으로 들어간 화면은 그 자리의 tab 이 이긴다
    if (typeof o[k] === 'string' && !(k === 'tab' && r.tab)) r[k] = o[k] as string
  }
  if (typeof o.seq === 'number') r.seq = o.seq
  return moved(r)
}

/** 설정에서 뺀 메뉴가 옮겨 간 곳 (옛 주소 `#/settings?tab=<id>` · 옛 알림) */
const MOVED_SETTINGS: Record<string, Route> = {
  plugins: { screen: 'plugins' },
  marketplace: { screen: 'market' },
  batch: { screen: 'trigger', tab: 'scheduler' },
  agents: { screen: 'settings', tab: 'models' },
}

/** 대화 탭에는 할 일 방만 있다: 할 일 없이 대화만 가리키는 옛 주소 · 옛 알림(`#/rooms?session=`)은 일반 대화 화면으로 */
const movedChat = (r: Route): Route => (r.screen === 'rooms' && r.session && !r.task ? chatRoute(r.session, r.seq) : r)

const moved = (r: Route): Route => (r.screen === 'settings' && r.tab && MOVED_SETTINGS[r.tab] ? { ...MOVED_SETTINGS[r.tab]! } : movedChat(r))

const SCREENS: ScreenId[] = ['today', 'tasks', 'explorer', 'disk', 'notepad', 'doc', 'sheet', 'slide', 'note', 'rooms', 'chats', 'graph', 'trigger', 'people', 'mail', 'help', 'plugins', 'plugin', 'market', 'settings']
/** 이름이 바뀌거나 다른 화면 안으로 들어간 화면 (예전 알림 · 해시) */
const MOVED: Record<string, Route> = {
  members: { screen: 'people' },
  board: { screen: 'tasks', key: BOARD_VIEW },
  docs: { screen: 'help', tab: 'docs' },
  skills: { screen: 'settings', tab: 'skills' },
}
const isScreen = (s: string): s is ScreenId => (SCREENS as string[]).includes(s)
const baseOf = (s: string): Route | null => (MOVED[s] ? { ...MOVED[s] } : isScreen(s) ? { screen: s } : null)
