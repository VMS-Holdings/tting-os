// content 줄의 탭 넷. 오늘 · 할 일 · 대화 는 화면 하나, Explorer 는 사이드바 Explorer 묶음의 화면들이다.
import type { MsgKey } from '../i18n'
import { go, type Route, type ScreenId } from './nav'

export type ViewId = 'today' | 'tasks' | 'chatting' | 'explorer'

export const VIEWS: { id: ViewId; label: MsgKey; key: string }[] = [
  { id: 'today', label: 'shell.nav_today', key: '1' },
  { id: 'tasks', label: 'shell.nav_tasks', key: '2' },
  { id: 'chatting', label: 'shell.view_chatting', key: '3' },
  { id: 'explorer', label: 'shell.view_explorer', key: '4' },
]

/** 사이드바 Explorer 묶음 순서. 처음 Explorer 탭을 열면 첫 화면이 보인다 */
export const EXPLORER_SCREENS = ['note', 'mail', 'people', 'trigger', 'graph', 'plugins'] as const satisfies readonly ScreenId[]

const SINGLE: Record<Exclude<ViewId, 'explorer'>, ScreenId> = { today: 'today', tasks: 'tasks', chatting: 'rooms' }
/** 탭에 속하지 않는 화면 (탭이 하나도 골라지지 않는다) */
const NO_VIEW: readonly ScreenId[] = ['help', 'settings']

export function viewOf(screen: ScreenId): ViewId | null {
  for (const [v, s] of Object.entries(SINGLE)) if (s === screen) return v as ViewId
  return NO_VIEW.includes(screen) ? null : 'explorer'
}

/** 탭마다 마지막 화면 (대화는 고른 방, Explorer 는 마지막 Explorer 화면) */
const last = new Map<ViewId, Route>()

export function remember(r: Route): void {
  const v = viewOf(r.screen)
  if (v === 'chatting' || v === 'explorer') last.set(v, r)
}

export function goView(v: ViewId): void {
  go(last.get(v) ?? (v === 'explorer' ? { screen: EXPLORER_SCREENS[0] } : { screen: SINGLE[v] }))
}
