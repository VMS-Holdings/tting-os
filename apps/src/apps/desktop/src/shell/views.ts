// heading 의 탭 넷. 오늘 · 할 일 · 대화 는 화면 하나, Explorer 는 폴더 화면과 사이드바 Explorer 묶음의 화면들이다.
import type { MsgKey } from '../i18n'
import { go, type Route, type ScreenId } from './nav'

export type ViewId = 'today' | 'tasks' | 'chatting' | 'explorer'

export const VIEWS: { id: ViewId; label: MsgKey; key: string }[] = [
  { id: 'today', label: 'shell.nav_today', key: '1' },
  { id: 'tasks', label: 'shell.nav_tasks', key: '2' },
  { id: 'chatting', label: 'shell.view_chatting', key: '3' },
  { id: 'explorer', label: 'shell.view_explorer', key: '4' },
]

/** Explorer 탭을 누르면 여는 폴더 화면 */
export const EXPLORER_HOME: Route = { screen: 'explorer' }

/** 사이드바 Explorer 묶음 순서 */
export const EXPLORER_SCREENS = ['note', 'mail', 'people', 'trigger', 'graph', 'plugins'] as const satisfies readonly ScreenId[]

const SINGLE: Record<Exclude<ViewId, 'explorer'>, ScreenId> = { today: 'today', tasks: 'tasks', chatting: 'rooms' }
/** 탭에 속하지 않는 화면 (탭이 하나도 골라지지 않는다) */
const NO_VIEW: readonly ScreenId[] = ['help', 'settings']

export function viewOf(screen: ScreenId): ViewId | null {
  for (const [v, s] of Object.entries(SINGLE)) if (s === screen) return v as ViewId
  return NO_VIEW.includes(screen) ? null : 'explorer'
}

/** 탭마다 마지막 자리 (대화는 고른 방, Explorer 는 보던 폴더) */
const last = new Map<ViewId, Route>()

export function remember(r: Route): void {
  if (r.screen === 'rooms') last.set('chatting', r)
  else if (r.screen === 'explorer') last.set('explorer', r)
}

/** Explorer 탭은 늘 폴더 화면을 연다: 다른 화면에서 누르면 보던 폴더, 폴더 화면에서 누르면 맨 위 */
export function goView(v: ViewId, from?: ScreenId): void {
  if (v === 'explorer') return go(from === 'explorer' ? EXPLORER_HOME : (last.get(v) ?? EXPLORER_HOME))
  go(last.get(v) ?? { screen: SINGLE[v] })
}
