// ⌘K 「바로 가기」: 화면 · 설정 메뉴 · 플러그인 화면을 이름으로 찾는다. 이름은 화면 언어와 상관없이 모든 언어로 맞춘다.
import type { MsgKey } from '../../i18n'
import type { Route } from '../../shell/nav'
import { EXPLORER_SCREENS, VIEWS } from '../../shell/views'
import { MENU_IDS } from '../settings/menus'

export interface Jump {
  id: string
  route: Route
  /** 문구 키. 플러그인 화면은 글 그대로(`text`) */
  label?: MsgKey
  text?: string
  /** 함께 찾을 다른 이름 */
  also?: MsgKey[]
  key?: string
  group: 'screen' | 'settings'
}

const view = (id: (typeof VIEWS)[number]['id'], route: Route, also?: MsgKey[]): Jump => {
  const v = VIEWS.find((x) => x.id === id)!
  return { id, route, label: v.label, key: v.key, also, group: 'screen' }
}

export const JUMPS: Jump[] = [
  view('today', { screen: 'today' }),
  view('tasks', { screen: 'tasks' }, ['tasks.board', 'tasks.list']),
  view('chatting', { screen: 'rooms' }, ['shell.nav_rooms']),
  view('explorer', { screen: 'explorer' }, ['explorer.archive', 'explorer.kind_folder']),
  ...EXPLORER_SCREENS.map((s): Jump => ({ id: s, route: { screen: s }, label: `shell.nav_${s}`, group: 'screen' })),
  { id: 'market', route: { screen: 'market' }, label: 'shell.nav_market', group: 'screen' },
  // 설정에서 옮겨 온 것: 예약(옛 「배치」) · 주기 작업
  { id: 'schedules', route: { screen: 'trigger', tab: 'scheduler' }, label: 'trigger.scheduler', also: ['shell.nav_trigger', 'trigger.batch_alias', 'batch.schedules', 'batch.jobs'], group: 'screen' },
  { id: 'loops', route: { screen: 'trigger', tab: 'loops' }, label: 'batch.loops', also: ['shell.nav_trigger'], group: 'screen' },
  { id: 'docs', route: { screen: 'help', tab: 'docs' }, label: 'shell.nav_docs', group: 'screen' },
  { id: 'help', route: { screen: 'help' }, label: 'shell.nav_help', key: '⌘/', group: 'screen' },
  { id: 'settings', route: { screen: 'settings' }, label: 'shell.nav_settings', key: '⌘,', group: 'screen' },
  ...MENU_IDS.map((m): Jump => ({ id: `settings:${m}`, route: { screen: 'settings', tab: m }, label: `settings.menu.${m}`, also: ['shell.nav_settings'], group: 'settings' })),
]

const words = (s: string) => s.toLowerCase().split(/[\s·&/]+/).filter(Boolean)

/** 친 낱말이 모두 이름의 어느 낱말 앞머리와 맞는 것만 */
export function matchJumps(jumps: Jump[], q: string, names: (key: MsgKey) => string[]): Jump[] {
  const typed = words(q)
  if (!typed.length) return jumps
  return jumps.filter((j) => {
    const has = [...(j.text ? [j.text] : []), ...(j.label ? [j.label, ...(j.also ?? [])] : []).flatMap(names)].flatMap(words)
    return typed.every((w) => has.some((h) => h.startsWith(w)))
  })
}
