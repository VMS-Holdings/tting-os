// 화면에 보여 줄 키 이름: Mac 기호로 적은 키를 이 컴퓨터 자판의 이름으로 바꾼다.

/** 이 화면을 보는 컴퓨터가 Mac 인가. 설정을 받기 전에도 맞아야 해서 브라우저가 말하는 것을 본다 */
const MAC = navigator.userAgent.includes('Mac')
const PC_KEYS: Record<string, string> = { '⌃': 'Ctrl', '⌥': 'Alt', '⇧': 'Shift', '⌘': 'Ctrl', '⌫': 'Backspace' }

/** Mac 기호로 적은 키(`⌘K`)를 이 컴퓨터 자판의 이름(`Ctrl+K`)으로. 화면 · 문구 · 문서의 앱 단축키는 모두 여기를 지난다 */
export function keyText(text: string, mac = MAC): string {
  if (mac) return text
  return text.replace(/[⌃⌥⇧⌘](?=[^\s`)])/g, (k) => `${PC_KEYS[k]}+`).replace(/[⌃⌥⇧⌘⌫]/g, (k) => PC_KEYS[k]!)
}
