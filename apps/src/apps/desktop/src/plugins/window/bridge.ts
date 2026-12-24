// 내장 window 보기 칸 → 셸 postMessage 다리. 외부 플러그인과 같은 메시지만 쓴다 (b02 §6-2).
import { watchPaneDrag } from '@tting-task-manager/ui'
import { frameClient } from '../../parts/post-message'
import type { SlotViews } from '../../parts/slot-views'

export interface FrameContext {
  workspace: string | null
  q: string
  status: string
  topic: string | null
  requests?: boolean
  /** 담당자 handle 과, 담당이 빈 할 일의 주인(나) */
  assignee?: string | null
  me?: string | null
  due?: string | null
  project?: string | null
  /** 화면 보기의 제목 줄에 둘 보기 전환 */
  views?: SlotViews | null
}

export interface FrameInit {
  lang: string
  theme: 'light' | 'dark'
  view: string | null
  route: unknown
  active?: boolean
  context: FrameContext | null
}

export class HostError extends Error {
  constructor(
    message: string,
    readonly code: string,
  ) {
    super(message)
  }
}

type Waiter = { resolve: (v: unknown) => void; reject: (e: Error) => void }
const waiting = new Map<number, Waiter>()
let seq = 0
let receive: (m: Record<string, unknown>) => void = () => {}
const client = frameClient((m) => receive(m))
const post = (msg: Record<string, unknown>) => {
  client.post(msg)
}

function ask<T>(msg: Record<string, unknown>): Promise<T> {
  return new Promise((resolve, reject) => {
    waiting.set(++seq, { resolve: resolve as (v: unknown) => void, reject })
    post({ ...msg, seq })
  })
}

/** 앱 RPC. 셸이 `plugins.host_call` 로 보내고 서버가 permissions.app 으로 거른다 */
export const host = <T>(method: string, args: Record<string, unknown> = {}) => ask<T>({ kind: 'host', method, args })
export const openTask = (ref: string) => post({ kind: 'open_task', ref })
export const toast = (text: string, level: 'info' | 'ok' | 'warn' | 'error' = 'info') => post({ kind: 'toast', text, level })
export const undoable = (label: string, ref: string) => post({ kind: 'undo', label, ref })
/** 칸 안의 오류에서 누른 「해결 시도하기」. 실패한 요청은 셸이 기억한다 */
export const errorHelp = (text: string) => post({ kind: 'error_help', text })
export const turnClosed = (key: string) => post({ kind: 'turn_closed', key })
/** 할 일 끌기를 셸에도 알린다: 끌려 가는 카드와 칸 밖의 놓을 곳은 셸이 그린다. 자리는 칸 안의 것이다 */
export function forwardDrag(label: (ref: string) => string): () => void {
  let on = false
  return watchPaneDrag((d, at) => {
    if (d?.detail && !on) {
      on = true
      post({ kind: 'drag_start', label: label(d.detail), ref: d.detail })
    }
    if (!on) return
    if (d) post({ kind: 'drag_move', ...at })
    else {
      on = false
      post({ kind: 'drag_end', ...at })
    }
  })
}
export const go = (route: unknown) => post({ kind: 'go', route })
export const open = (url: string) => post({ kind: 'open', url })
/** 화면 제목 줄의 세 단추: 검색 · 할 일 합치기 · 새 할 일은 셸이 한다 */
export const action = (name: string) => post({ kind: 'action', name })
/** 제목 줄의 보기 전환에서 고른 것 */
export const pickView = (key: string) => post({ kind: 'slot_view', key })
export const chooseView = (view: string, use: string) => post({ kind: 'slot_choose', view, use })
export const tourRect = (target: string, rect: { x: number; y: number; width: number; height: number } | null) => post({ kind: 'tour_rect', target, rect })

export interface Handlers {
  init: (m: FrameInit) => void
  context: (c: FrameContext) => void
  theme: (t: 'light' | 'dark') => void
  event: (e: unknown) => void
  tick: () => void
  route?: (r: unknown) => void
  active?: (a: boolean) => void
  tour?: (target: string | null) => void
  command?: (name: unknown) => void
}

const typing = (el: Element | null) =>
  !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || (el as HTMLElement).isContentEditable)

/** 칸에 초점이 있어도 셸 단축키가 듣게 넘긴다. 칸 안 메뉴 · 창이 열려 있으면 넘기지 않는다 */
function forwardKeys() {
  window.addEventListener('keydown', (e) => {
    const mod = e.metaKey || e.ctrlKey
    if (!mod && (typing(document.activeElement) || document.querySelector('[role=menu],[role=dialog],[role=alertdialog]'))) return
    if (e.key.length !== 1 && e.key !== 'Escape') return
    post({ kind: 'key', key: e.key, code: e.code, metaKey: e.metaKey, ctrlKey: e.ctrlKey, shiftKey: e.shiftKey, altKey: e.altKey })
  })
}

/** Ctrl 을 혼자 누르고 있는 시간(AI 비서 부르기)은 셸이 센다. 칸은 누름 · 뗌 · 끊김만 알린다 */
function forwardHold() {
  let holding = false
  const end = (on: 'up' | 'cancel') => {
    if (!holding) return
    holding = false
    post({ kind: 'hold', on })
  }
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.repeat) return
      if (e.key === 'Control' && !e.altKey && !e.shiftKey && !e.metaKey) {
        holding = true
        post({ kind: 'hold', on: 'down', key: e.key })
      } else end('cancel')
    },
    true,
  )
  window.addEventListener('keyup', (e) => e.key === 'Control' && end('up'), true)
  window.addEventListener('pointerdown', () => end('cancel'), true)
  window.addEventListener('blur', () => end('cancel'))
}

export function connect(h: Handlers): void {
  receive = (m) => {
    const w = typeof m.seq === 'number' ? waiting.get(m.seq) : undefined
    switch (m.kind) {
      case 'init':
        h.init(m as unknown as FrameInit)
        break
      case 'context':
        if (m.context) h.context(m.context as FrameContext)
        break
      case 'theme':
        if (m.theme === 'light' || m.theme === 'dark') h.theme(m.theme)
        break
      case 'event':
        h.event(m.event)
        break
      case 'route':
        h.route?.(m.route)
        break
      case 'active':
        h.active?.(!!m.active)
        break
      case 'tour':
        h.tour?.(typeof m.target === 'string' ? m.target : null)
        break
      case 'tick':
        h.tick()
        break
      case 'command':
        h.command?.(m.name)
        break
      case 'result': {
        if (!w) break
        waiting.delete(m.seq as number)
        const err = m.error as { message?: string; code?: string } | undefined
        if (m.ok) w.resolve(m.value)
        else w.reject(new HostError(err?.message ?? 'error', err?.code ?? 'error'))
        break
      }
    }
  }
  forwardKeys()
  forwardHold()
  client.start()
}
