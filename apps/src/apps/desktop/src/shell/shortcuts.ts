// 단축키 단일 소스. Help 화면과 키 처리 둘 다 여기서 읽는다.
import type { MsgKey } from '../i18n'

type ShortcutGroup = 'everywhere' | 'lists' | 'cards' | 'folders' | 'float' | 'fields'

interface Shortcut {
  group: ShortcutGroup
  /** 보여 줄 키 (⌘ ⌥ ⇧ 기호) */
  keys: string[]
  label: MsgKey
  /** 설정에서 바꿀 수 있는 전역 단축키. `keys` 대신 설정 값을 보인다 */
  setting?: 'quick_chat'
}

export const SHORTCUT_GROUPS: { id: ShortcutGroup; label: MsgKey }[] = [
  { id: 'everywhere', label: 'shell.sc_group_everywhere' },
  { id: 'lists', label: 'shell.sc_group_lists' },
  { id: 'cards', label: 'shell.sc_group_cards' },
  { id: 'folders', label: 'shell.sc_group_folders' },
  { id: 'float', label: 'shell.sc_group_float' },
  { id: 'fields', label: 'shell.sc_group_fields' },
]

export const SHORTCUTS: Shortcut[] = [
  { group: 'everywhere', keys: ['⌘', 'K'], label: 'shell.sc_search' },
  { group: 'everywhere', keys: ['⌘', ','], label: 'shell.sc_settings' },
  { group: 'everywhere', keys: ['⌘', '/'], label: 'shell.sc_help' },
  { group: 'everywhere', keys: ['⌘', '['], label: 'shell.sc_back' },
  { group: 'everywhere', keys: ['⌘', ']'], label: 'shell.sc_forward' },
  { group: 'everywhere', keys: ['1', '–', '4'], label: 'shell.sc_screen' },
  { group: 'everywhere', keys: ['N'], label: 'shell.new_task' },
  { group: 'everywhere', keys: ['z'], label: 'shell.sc_undo' },
  { group: 'everywhere', keys: ['⌘', 'R'], label: 'shell.sc_refresh' },
  { group: 'everywhere', keys: ['⌘', '+'], label: 'shell.sc_zoom_in' },
  { group: 'everywhere', keys: ['⌘', '-'], label: 'shell.sc_zoom_out' },
  { group: 'everywhere', keys: ['⌘', '0'], label: 'shell.sc_zoom_reset' },
  { group: 'everywhere', keys: [], label: 'shell.sc_quick', setting: 'quick_chat' },
  { group: 'everywhere', keys: ['⌘'], label: 'assistant.sc_hold' },
  { group: 'everywhere', keys: ['⌘'], label: 'assistant.sc_hold_voice' },
  { group: 'lists', keys: ['↑', '↓'], label: 'shell.sc_list_move' },
  { group: 'lists', keys: ['Enter'], label: 'shell.sc_list_open' },
  { group: 'cards', keys: ['⋯'], label: 'shell.sc_card_menu' },
  { group: 'cards', keys: ['Drag'], label: 'shell.sc_card_drag' },
  { group: 'folders', keys: ['←', '→', '↑', '↓'], label: 'shell.sc_folder_move' },
  { group: 'folders', keys: ['Enter'], label: 'shell.sc_folder_open' },
  { group: 'folders', keys: ['⌘', '↑'], label: 'shell.sc_folder_up' },
  { group: 'folders', keys: ['F2'], label: 'shell.sc_folder_rename' },
  { group: 'folders', keys: ['⌘', '⌫'], label: 'shell.sc_folder_archive' },
  { group: 'float', keys: ['Enter'], label: 'shell.sc_float_send' },
  { group: 'float', keys: ['⌘', 'Enter'], label: 'shell.sc_float_open' },
  { group: 'float', keys: ['⇧', 'Enter'], label: 'shell.sc_field_newline' },
  { group: 'float', keys: ['Esc'], label: 'shell.sc_float_close' },
  { group: 'fields', keys: ['Enter'], label: 'shell.sc_field_send' },
  { group: 'fields', keys: ['⇧', 'Enter'], label: 'shell.sc_field_newline' },
  { group: 'fields', keys: ['⌘', 'Enter'], label: 'shell.sc_field_draft' },
  { group: 'fields', keys: ['Esc'], label: 'shell.sc_field_cancel' },
]

/** 입력칸에 있을 때는 한 글자 단축키를 무시 */
export function isTyping(e: KeyboardEvent): boolean {
  const el = e.target as HTMLElement | null
  if (!el) return false
  const tag = el.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable
}
