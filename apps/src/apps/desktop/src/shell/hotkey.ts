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

/** 이 화면을 보는 컴퓨터가 Mac 인가. 설정을 받기 전에도 맞아야 해서 브라우저가 말하는 것을 본다 */
const MAC = navigator.userAgent.includes('Mac')
const PC_KEYS: Record<string, string> = { '⌃': 'Ctrl', '⌥': 'Alt', '⇧': 'Shift', '⌘': 'Ctrl', '⌫': 'Backspace' }

/** Mac 기호로 적은 키(`⌘K`)를 이 컴퓨터 자판의 이름(`Ctrl+K`)으로. 화면 · 문구 · 문서의 앱 단축키는 모두 여기를 지난다 */
export function keyText(text: string, mac = MAC): string {
  if (mac) return text
  // 빠른 대화의 기본 키는 Windows · Linux 에서 다르다 (platform 의 QUICK_CHAT_SHORTCUT)
  return text.replaceAll('⌥Space', '⌃⌥Space').replace(/[⌃⌥⇧⌘](?=[^\s`)])/g, (k) => `${PC_KEYS[k]}+`).replace(/[⌃⌥⇧⌘⌫]/g, (k) => PC_KEYS[k]!)
}
