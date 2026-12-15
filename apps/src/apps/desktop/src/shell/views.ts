// 맨 위 네 보기. 오늘 · 보드 · 대화 는 화면 하나, Window 는 사이드바를 가진 모드다 (할 일 목록은 Window 안).
import type { MsgKey } from '../i18n'
import { go, type Route, type ScreenId } from './nav'

export type ViewId = 'today' | 'board' | 'chatting' | 'window'

export const VIEWS: { id: ViewId; label: MsgKey; key: string }[] = [
  { id: 'today', label: 'shell.nav_today', key: '1' },
  { id: 'board', label: 'tasks.board', key: '2' },
  { id: 'chatting', label: 'shell.view_chatting', key: '3' },
  { id: 'window', label: 'shell.view_window', key: '4' },
]

/** Window 모드 사이드바 순서. 처음 Window 를 열면 첫 화면이 보인다 */
export const WINDOW_SCREENS = ['note', 'tasks', 'mail', 'people', 'graph', 'trigger', 'market'] as const satisfies readonly ScreenId[]

const SINGLE: Record<Exclude<ViewId, 'window'>, ScreenId> = { today: 'today', board: 'board', chatting: 'rooms' }

export function viewOf(screen: ScreenId): ViewId {
  for (const [v, s] of Object.entries(SINGLE)) if (s === screen) return v as ViewId
  return 'window'
}

/** 보기마다 마지막 화면 (Chatting 은 고른 방, Window 는 마지막 Window 화면) */
const last = new Map<ViewId, Route>()

export function remember(r: Route): void {
  if (r.screen !== 'settings') last.set(viewOf(r.screen), r)
}

export function goView(v: ViewId): void {
  go(last.get(v) ?? (v === 'window' ? { screen: WINDOW_SCREENS[0] } : { screen: SINGLE[v] }))
}
