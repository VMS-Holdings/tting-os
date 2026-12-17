// WebKit 은 macOS 한글 입력기에서 조합 이벤트를 내지 않고 insertText → insertReplacementText 로 글자를 제자리에서 고쳐 쓴다.
// xterm 은 고친 것을 버려 첫 자모만 셸에 들어가므로, 음절이 끝날 때까지 들고 있다가 보낸다 (xterm.js #6284)
import type { Terminal } from '@xterm/xterm'

type Edit = Pick<InputEvent, 'inputType' | 'data' | 'isComposing'>
type Key = Pick<KeyboardEvent, 'key' | 'keyCode'>

const SYLLABLE = /^\p{Script=Hangul}$/u
const MODIFIERS = ['Shift', 'Control', 'Alt', 'Meta', 'CapsLock']
/** 입력기가 가져간 키의 keyCode. 이 keydown 은 그 키가 낸 input 뒤에 온다 */
const IME_KEY = 229

/** `input` · `keydown` 이 true 를 돌려주면 xterm 에 넘기지 않는다 */
export function hangulComposer(send: (text: string) => void, show: (syllable: string) => void) {
  let held = ''
  let took = false
  const hold = (s: string) => {
    held = s
    show(s)
  }
  const flush = () => {
    const s = held
    if (!s) return
    hold('')
    send(s)
  }
  const edit = ({ inputType, data, isComposing }: Edit): boolean => {
    if (isComposing) return false
    if (inputType === 'insertText' && data) {
      const open = held !== ''
      flush()
      if (SYLLABLE.test(data)) hold(data)
      else if (open) send(data)
      else return false
      return true
    }
    if (!held) return false
    if (inputType === 'insertReplacementText' && data) hold(data)
    else if (inputType === 'deleteContentBackward') hold('')
    else return false
    return true
  }
  return {
    flush,
    input: (e: Edit): boolean => (took = edit(e)),
    keydown(e: Key): boolean {
      const mine = e.keyCode === IME_KEY && (took || held !== '')
      took = false
      if (e.keyCode !== IME_KEY && !MODIFIERS.includes(e.key)) flush()
      return mine
    },
  }
}

export function attachHangul(term: Terminal, host: HTMLElement): void {
  const view = host.querySelector<HTMLElement>('.composition-view')!
  const screen = host.querySelector<HTMLElement>('.xterm-screen')!
  const place = () => {
    const { cursorX, cursorY } = term.buffer.active
    const height = `${screen.clientHeight / term.rows}px`
    Object.assign(view.style, {
      left: `${(Math.min(cursorX, term.cols - 1) * screen.clientWidth) / term.cols}px`,
      top: `${(cursorY * screen.clientHeight) / term.rows}px`,
      height,
      lineHeight: height,
      fontFamily: term.options.fontFamily,
      fontSize: `${term.options.fontSize}px`,
    })
  }
  const composer = hangulComposer(
    (text) => term.input(text),
    (syllable) => {
      view.textContent = syllable
      view.classList.toggle('active', syllable !== '')
      if (!syllable) return
      term.scrollToBottom()
      place()
    },
  )
  term.onCursorMove(() => view.classList.contains('active') && place())
  // xterm 이 textarea 에서 듣기 전에 받는다
  host.addEventListener('input', (e) => composer.input(e as InputEvent) && e.stopPropagation(), true)
  host.addEventListener('keydown', (e) => composer.keydown(e) && e.stopPropagation(), true)
  host.addEventListener('blur', composer.flush, true)
  host.addEventListener('paste', composer.flush, true)
}
