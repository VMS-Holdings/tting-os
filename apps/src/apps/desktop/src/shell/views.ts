// heading 의 탭(할 일을 보는 세 가지 보기)과 숫자 키로 가는 자리 넷. 탭마다 보일 화면을 `on` 에 적는다: 다른 메뉴에서는 나오지 않는다.
import type { MsgKey } from '../i18n'
import { go, type Route, type ScreenId } from './nav'

export type ViewId = 'tasks' | 'chatting' | 'explorer'
export type PlaceId = 'today' | ViewId

const TASK_SCREENS: readonly ScreenId[] = ['tasks', 'rooms', 'explorer']

export const VIEWS: { id: ViewId; label: MsgKey; on: readonly ScreenId[] }[] = [
  { id: 'tasks', label: 'shell.nav_tasks', on: TASK_SCREENS },
  { id: 'chatting', label: 'shell.view_chatting', on: TASK_SCREENS },
  { id: 'explorer', label: 'shell.view_explorer', on: TASK_SCREENS },
]

/** 이 화면의 heading 에 보일 탭 */
export const viewsOn = (screen: ScreenId) => VIEWS.filter((v) => v.on.includes(screen))

export const PLACES: { id: PlaceId; label: MsgKey; key: string }[] = [{ id: 'today' as const, label: 'shell.nav_today' as const }, ...VIEWS].map(({ id, label }, i) => ({ id, label, key: String(i + 1) }))

/** Explorer 탭을 누르면 여는 폴더 화면 */
export const EXPLORER_HOME: Route = { screen: 'explorer' }

/** 사이드바 묶음 순서. 「할 일」은 heading 의 「할 일」 탭과 같은 화면이다 */
export const SIDE_EXPLORER = ['tasks', 'chats', 'note', 'mail', 'people', 'trigger', 'graph'] as const satisfies readonly ScreenId[]
export const SIDE_EXTENSIONS = ['plugins'] as const satisfies readonly ScreenId[]

const SCREEN_OF: Record<ViewId, ScreenId> = { tasks: 'tasks', chatting: 'rooms', explorer: 'explorer' }

export function viewOf(screen: ScreenId): ViewId | null {
  for (const v of VIEWS) if (SCREEN_OF[v.id] === screen) return v.id
  return null
}

/** 마지막 자리 (대화 탭은 고른 방, Explorer 는 보던 폴더, 일반 대화는 고른 대화) */
const last = new Map<ViewId | 'chats', Route>()

/** 고른 일반 대화는 앱을 다시 켜도 다시 연다 */
const CHAT_KEY = 'tting-task-manager.last-chat'
const storage = (f: (s: Storage) => void) => {
  try {
    if (typeof localStorage !== 'undefined') f(localStorage)
  } catch {
    /* 저장 못 해도 이번 실행에는 기억한다 */
  }
}
storage((s) => {
  const session = s.getItem(CHAT_KEY)
  if (session) last.set('chats', { screen: 'chats', session })
})

export function remember(r: Route): void {
  if (r.screen === 'rooms') last.set('chatting', r)
  else if (r.screen === 'explorer') last.set('explorer', r)
  else if (r.screen === 'chats') {
    last.set('chats', r)
    storage((s) => (r.session ? s.setItem(CHAT_KEY, r.session) : s.removeItem(CHAT_KEY)))
  }
}

export const sideRoute = (s: ScreenId): Route => (s === 'chats' ? (last.get('chats') ?? { screen: s }) : { screen: s })

/** 고른 대화가 할 일 방으로 옮겨 갔으면 일반 대화가 그 대화를 다시 열지 않게 한다 */
export function forgetChat(): void {
  last.delete('chats')
  storage((s) => s.removeItem(CHAT_KEY))
}

/** Explorer 탭은 늘 폴더 화면을 연다: 다른 화면에서 누르면 보던 폴더, 폴더 화면에서 누르면 맨 위 */
export function goView(v: ViewId, from?: ScreenId): void {
  if (v === 'explorer') return go(from === 'explorer' ? EXPLORER_HOME : (last.get(v) ?? EXPLORER_HOME))
  go(last.get(v) ?? { screen: SCREEN_OF[v] })
}

export function goPlace(p: PlaceId, from?: ScreenId): void {
  if (p === 'today') go({ screen: 'today' })
  else goView(p, from)
}
