// 단축키 단일 소스. Help 화면과 키 처리 둘 다 여기서 읽는다.
import type { MsgKey } from '../i18n'
import type { ScreenId } from './nav'

type ShortcutGroup = 'everywhere' | 'lists' | 'cards' | 'fields'

interface Shortcut {
  group: ShortcutGroup
  /** 보여 줄 키 (⌘ ⌥ ⇧ 기호) */
  keys: string[]
  label: MsgKey
}

export const SHORTCUT_GROUPS: { id: ShortcutGroup; label: MsgKey }[] = [
  { id: 'everywhere', label: 'shell.sc_group_everywhere' },
  { id: 'lists', label: 'shell.sc_group_lists' },
  { id: 'cards', label: 'shell.sc_group_cards' },
  { id: 'fields', label: 'shell.sc_group_fields' },
]

export const SHORTCUTS: Shortcut[] = [
  { group: 'everywhere', keys: ['⌘', 'K'], label: 'shell.sc_search' },
  { group: 'everywhere', keys: ['⌘', ','], label: 'shell.sc_settings' },
  { group: 'everywhere', keys: ['⌘', '/'], label: 'shell.sc_help' },
  { group: 'everywhere', keys: ['⌘', '['], label: 'shell.sc_back' },
  { group: 'everywhere', keys: ['1', '–', '9'], label: 'shell.sc_screen' },
  { group: 'everywhere', keys: ['z'], label: 'shell.sc_undo' },
  { group: 'everywhere', keys: ['⌘', 'R'], label: 'shell.sc_refresh' },
  { group: 'everywhere', keys: ['⌥', 'Space'], label: 'shell.sc_quick' },
  { group: 'lists', keys: ['↑', '↓'], label: 'shell.sc_list_move' },
  { group: 'lists', keys: ['Enter'], label: 'shell.sc_list_open' },
  { group: 'cards', keys: ['⋯'], label: 'shell.sc_card_menu' },
  { group: 'cards', keys: ['Drag'], label: 'shell.sc_card_drag' },
  { group: 'fields', keys: ['Enter'], label: 'shell.sc_field_send' },
  { group: 'fields', keys: ['⇧', 'Enter'], label: 'shell.sc_field_newline' },
  { group: 'fields', keys: ['⌘', 'Enter'], label: 'shell.sc_field_draft' },
  { group: 'fields', keys: ['Esc'], label: 'shell.sc_field_cancel' },
]

/** 숫자 키 → 화면 (8·9 는 플러그인 메뉴) */
export const NUMBER_SCREENS: Record<string, Extract<ScreenId, 'today' | 'tasks' | 'notes' | 'rooms' | 'graph' | 'trigger' | 'members'>> = {
  '1': 'today',
  '2': 'tasks',
  '3': 'notes',
  '4': 'rooms',
  '5': 'graph',
  '6': 'trigger',
  '7': 'members',
}

/** 입력칸에 있을 때는 한 글자 단축키를 무시 */
export function isTyping(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null
  if (!el) return false
  const tag = el.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable
}
