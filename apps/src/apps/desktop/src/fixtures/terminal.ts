// 가짜 셸 (예시 자료 · E2E): 친 글을 되비추고, 정해 둔 명령에만 답한다
import type { TermEvent, TermPort } from '../shell/terminal'
import { upgrade } from './chat'
import { install } from './clis'

const PROMPT = '\x1b[32macme\x1b[0m \x1b[34m~\x1b[0m % '
const encode = (s: string): ArrayBuffer => new TextEncoder().encode(s).buffer as ArrayBuffer

function answer(line: string, size: { cols: number; rows: number }): string {
  const [cmd, ...rest] = line.trim().split(/\s+/)
  if (!cmd) return ''
  if (cmd === 'echo') return `${rest.join(' ')}\r\n`
  if (cmd === 'stty') return `${size.rows} ${size.cols}\r\n`
  if (cmd === 'ls') return '\x1b[34mDesktop\x1b[0m    \x1b[34mDocuments\x1b[0m  회의록.md  notes.txt\r\n'
  if (cmd === 'tting-task-manager') return 'tting-task-manager 0.1.0\r\n'
  if (line.startsWith('claude mcp add')) return `Added MCP server \x1b[1m${rest.find((w) => w.endsWith('-connect'))}\x1b[0m to user config\r\n`
  return `sh: command not found: ${cmd}\r\n`
}

export function fakeTerminal(): TermPort {
  let on: (e: TermEvent) => void = () => {}
  let size = { cols: 80, rows: 24 }
  let line = ''
  /** `cat` 이 앞에 떠 있다 */
  let busy = false
  const out = (s: string) => on(encode(s))
  const end = (code: number | null) => setTimeout(() => on({ exit: code }), 0)
  const enter = () => {
    const cmd = line
    line = ''
    out('\r\n')
    if (busy) return out(`${cmd}\r\n`)
    if (cmd.trim().startsWith('exit')) return void end(Number(cmd.trim().split(' ')[1] ?? 0))
    if (cmd.trim() === 'cat') return void (busy = true)
    const installed = () => {
      busy = false
      out(`Installed\r\n${PROMPT}`)
    }
    if (install(cmd, installed)) return ((busy = true), out('Downloading...\r\n'))
    if (upgrade(cmd, installed)) return ((busy = true), out('[sudo] password for alex: \r\n'))
    out(answer(cmd, size) + PROMPT)
  }
  const type = (data: string) => {
    const text = data.replace(/\x1b\[20[01]~/g, '')
    for (const c of text) {
      if (c === '\r') enter()
      else if (c === '\x03') {
        busy = false
        line = ''
        out(`^C\r\n${PROMPT}`)
      } else if (c === '\x7f') {
        line = line.slice(0, -1)
        out('\b \b')
      } else if (c === '\x1b') out('^[')
      else {
        line += c
        out(c)
      }
    }
  }
  return {
    open: async (s, listen) => {
      on = listen
      size = s
      line = ''
      busy = false
      setTimeout(() => out(PROMPT), 60)
      return new ArrayBuffer(0)
    },
    write: async (data) => type(data),
    ack: async () => {},
    resize: async (s) => void (size = s),
    run: async (cmd) => {
      if (busy) return false
      await new Promise((r) => setTimeout(r, 120))
      type(`${cmd}\r`)
      return true
    },
    close: async () => void end(null),
  }
}
