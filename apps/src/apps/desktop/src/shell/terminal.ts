// 명령줄 화면의 터미널. xterm 과 셸은 하나뿐이고, 화면을 떠나도 뗐다 붙일 뿐 그대로 산다.
import { ANSI_TOKENS, readTokenColors, toast } from '@tting-task-manager/ui'
import type { FitAddon } from '@xterm/addon-fit'
import type { ITheme, Terminal } from '@xterm/xterm'
import * as React from 'react'
import { CallError, errorText, inTauri, openUrl, type RpcError } from '../api'
import { t } from '../i18n'
import { copyText } from './clipboard'
import { attachHangul } from './hangul'

export interface TermSize {
  cols: number
  rows: number
}

export type TermEvent = ArrayBuffer | { exit: number | null }

/** 셸과 잇는 길. Tauri 명령 `term_*`, 밖에서는 fixtures/terminal */
export interface TermPort {
  /** 열거나 살아 있는 셸에 다시 붙는다. 다시 붙었으면 최근 출력을 돌려준다 */
  open: (size: TermSize, on: (e: TermEvent) => void) => Promise<ArrayBuffer>
  write: (data: string) => Promise<void>
  ack: (bytes: number) => Promise<void>
  resize: (size: TermSize) => Promise<void>
  /** 셸이 다른 일을 하고 있어 넣지 못했으면 false */
  run: (line: string) => Promise<boolean>
  close: () => Promise<void>
}

export type TermPhase = 'idle' | 'starting' | 'running' | 'ended'
interface State {
  phase: TermPhase
  code: number | null
}

const SCROLLBACK = 5000
/** 그린 양을 이만큼 모아서 알린다. 셸을 세우는 한도(512 KiB)보다 넉넉히 작다 */
const ACK_BYTES = 64 * 1024
const FONT_PX = 12
/** 패널을 접어 줄이 이보다 적으면 셸의 크기를 바꾸지 않는다 */
const MIN_ROWS = 3

let state: State = { phase: 'idle', code: null }
const subs = new Set<() => void>()
const set = (s: State) => {
  state = s
  subs.forEach((f) => f())
}
const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}
export const useTerminal = (): State => React.useSyncExternalStore(subscribe, () => state)

async function tauriPort(): Promise<TermPort> {
  const { Channel, invoke } = await import('@tauri-apps/api/core')
  const call = <R,>(cmd: string, args?: Record<string, unknown>) =>
    invoke<R>(cmd, args).catch((e: unknown) => {
      throw new CallError(e as RpcError)
    })
  return {
    open: (size, on) => call('term_open', { ...size, output: new Channel<TermEvent>(on) }),
    write: (data) => call('term_write', { data }),
    ack: (bytes) => call('term_ack', { bytes }),
    resize: (size) => call('term_resize', { ...size }),
    run: (line) => call('term_run', { line }),
    close: () => call('term_close'),
  }
}

let port: TermPort | null = null
let view: { term: Terminal; fit: FitAddon; host: HTMLElement } | null = null
/** 셸이 열리면 돌릴 명령 */
let queued: string | null = null
/** 다음에 붙을 때 커서를 둔다 */
let wantsFocus = false

let outbox = ''
let sending = false
/** 친 순서대로 하나씩 보낸다. 보내는 사이에 친 것은 모아서 다음에 보낸다.
 *  되돌려 준 출력 속 물음에 xterm 이 하는 답은 셸에 넣지 않는다(그동안은 `starting` 이다) */
async function send(data: string): Promise<void> {
  if (state.phase !== 'running') return
  outbox += data
  if (sending) return
  sending = true
  try {
    while (outbox) {
      const now = outbox
      outbox = ''
      await port?.write(now)
    }
  } finally {
    sending = false
  }
}

function colors(): ITheme {
  const c = readTokenColors(['bg', 'ink', 'ink2', 'muted', 'accent-soft'])
  const ansi = readTokenColors(ANSI_TOKENS.map((n) => `ansi-${n}` as const))
  const theme: ITheme = {
    background: c.bg,
    foreground: c.ink,
    cursor: c.ink,
    cursorAccent: c.bg,
    selectionBackground: c['accent-soft'],
    black: c.muted,
    white: c.ink,
    brightBlack: c.ink2,
    brightWhite: c.ink,
  }
  for (const n of ANSI_TOKENS) {
    theme[n] = ansi[`ansi-${n}`]
    theme[`bright${n[0]!.toUpperCase()}${n.slice(1)}` as 'brightRed'] = ansi[`ansi-${n}`]
  }
  return theme
}

/** 복사는 ⌘C · Ctrl+Shift+C, 붙여넣기는 브라우저의 paste 사건을 xterm 이 받는다 */
function onKey(term: Terminal, e: KeyboardEvent): boolean {
  const combo = e.metaKey ? !e.ctrlKey && !e.altKey : e.ctrlKey && e.shiftKey
  const key = e.key.toLowerCase()
  if (!combo || (key !== 'c' && key !== 'v')) return true
  if (key === 'c' && e.type === 'keydown' && term.hasSelection()) {
    e.preventDefault()
    void copyText(term.getSelection())
  }
  return false
}

async function create(host: HTMLElement) {
  const [{ Terminal }, { FitAddon }] = await Promise.all([import('@xterm/xterm'), import('@xterm/addon-fit'), import('@xterm/xterm/css/xterm.css')])
  const term = new Terminal({
    fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--font-mono') || 'monospace',
    fontSize: FONT_PX,
    scrollback: SCROLLBACK,
    minimumContrastRatio: 4.5,
    cursorInactiveStyle: 'outline',
    theme: colors(),
    linkHandler: { activate: (_, uri) => void openUrl(uri) },
  })
  const fit = new FitAddon()
  term.loadAddon(fit)
  term.open(host)
  term.attachCustomKeyEventHandler((e) => onKey(term, e))
  term.textarea?.setAttribute('aria-label', t('tools.terminal_input'))
  attachHangul(term, host)
  term.onData((d) => void send(d))
  term.onResize((s) => {
    if (state.phase === 'running') void port?.resize({ cols: s.cols, rows: s.rows })
  })
  return { term, fit, host }
}

async function start(term: Terminal): Promise<void> {
  if (state.phase === 'starting' || state.phase === 'running') return
  set({ phase: 'starting', code: null })
  port ??= inTauri ? await tauriPort() : (await import('../fixtures/terminal')).fakeTerminal()
  let drawn = 0
  const handle = (e: TermEvent) => {
    if (!(e instanceof ArrayBuffer)) return term.write('', () => set({ phase: 'ended', code: e.exit }))
    term.write(new Uint8Array(e), () => {
      drawn += e.byteLength
      if (drawn < ACK_BYTES) return
      void port?.ack(drawn)
      drawn = 0
    })
  }
  // 최근 출력보다 먼저 온 새 출력은 잠깐 세워 둔다
  let early: TermEvent[] | null = []
  try {
    const recent = await port.open({ cols: term.cols, rows: term.rows }, (e) => (early ? early.push(e) : handle(e)))
    if (recent.byteLength) await new Promise<void>((done) => term.write(new Uint8Array(recent), done))
    set({ phase: 'running', code: null })
    const held = early
    early = null
    held.forEach(handle)
    void flushQueued()
  } catch (e) {
    queued = null
    set({ phase: 'ended', code: null })
    toast(t('tools.terminal_failed', { message: errorText(e) }), { level: 'error' })
  }
}

async function flushQueued(): Promise<void> {
  const line = queued
  if (!line) return
  queued = null
  focusTerminal()
  if (!(await port?.run(line))) toast(t('tools.terminal_busy'), { level: 'warn' })
}

export function focusTerminal(): void {
  wantsFocus = !view?.host.isConnected
  if (!wantsFocus) view?.term.focus()
}

function fit(): void {
  if ((view?.fit.proposeDimensions()?.rows ?? 0) >= MIN_ROWS) view?.fit.fit()
}

let mounting: Promise<void> = Promise.resolve()

/** `el` 안에 터미널을 붙인다. 처음이면 셸도 연다. 돌려준 함수로 뗀다 */
export function mountTerminal(el: HTMLElement): () => void {
  let gone = false
  const resize = new ResizeObserver(() => !gone && fit())
  mounting = mounting.then(async () => {
    if (gone) return
    if (view) el.append(view.host)
    else {
      const host = document.createElement('div')
      host.className = 'size-full'
      el.append(host)
      view = await create(host)
    }
    if (gone) return view.host.remove()
    fit()
    resize.observe(el)
    if (wantsFocus) focusTerminal()
    if (state.phase === 'idle') await start(view.term)
  })
  return () => {
    gone = true
    resize.disconnect()
    view?.term.blur()
    view?.host.remove()
  }
}

export function themeTerminal(): void {
  if (view) view.term.options.theme = colors()
}

export function reopenTerminal(): void {
  if (!view) return
  view.term.reset()
  focusTerminal()
  void start(view.term)
}

export const closeTerminal = (): void => void port?.close()

/** 터미널에서 명령을 돌린다. 아직 열리지 않았으면 열린 뒤에 돈다 */
export function runInTerminal(line: string): void {
  queued = line
  if (state.phase === 'running') void flushQueued()
  else if (state.phase === 'ended') reopenTerminal()
}
