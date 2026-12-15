// 전역 단축키 글(`Alt+Space` · `Ctrl+Shift+K`)과 눌린 키 · 보여 줄 기호. 서버의 normalize_shortcut 과 같은 글을 만든다.

const MODS = ['Ctrl', 'Alt', 'Shift', 'Cmd'] as const
const NAMED = new Set([
  'Space', 'Enter', 'Tab', 'Home', 'End', 'PageUp', 'PageDown', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight',
  'Comma', 'Period', 'Slash', 'Semicolon', 'Quote', 'BracketLeft', 'BracketRight', 'Backslash', 'Minus', 'Equal', 'Backquote',
])
const CAPS: Record<string, string> = {
  ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Comma: ',', Period: '.', Slash: '/', Semicolon: ';', Quote: "'",
  BracketLeft: '[', BracketRight: ']', Backslash: '\\', Minus: '-', Equal: '=', Backquote: '`',
}
const MAC_MODS: Record<string, string> = { Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Cmd: '⌘' }

type Press = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>

const keyName = (code: string): string | null => /^Key([A-Z])$/.exec(code)?.[1] ?? /^Digit(\d)$/.exec(code)?.[1] ?? (/^F([1-9]|1\d|2[0-4])$/.test(code) || NAMED.has(code) ? code : null)

/** 누른 키 → 단축키 글. 아직 모자라면(조합 키만 눌렀거나 글자 키를 혼자 눌렀으면) null */
export function shortcutOf(e: Press): string | null {
  const key = keyName(e.code)
  if (!key) return null
  const held = e.ctrlKey || e.altKey || e.metaKey
  if (!held && !/^F\d+$/.test(key)) return null
  const on = { Ctrl: e.ctrlKey, Alt: e.altKey, Shift: e.shiftKey, Cmd: e.metaKey }
  return [...MODS.filter((m) => on[m]), key].join('+')
}

export function keycaps(shortcut: string, mac: boolean): string[] {
  if (!shortcut) return []
  return shortcut.split('+').map((k) => (mac ? MAC_MODS[k] : k === 'Cmd' ? 'Win' : undefined) ?? CAPS[k] ?? k)
}
