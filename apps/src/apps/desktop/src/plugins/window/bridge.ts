// 내장 window 보기 칸 → 셸 postMessage 다리. 외부 플러그인과 같은 메시지만 쓴다 (b02 §6-2).
import { postTo } from '../../parts/post-message'
export interface FrameContext {
  workspace: string | null
  q: string
  status: string
  topic: string | null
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
const post = (msg: Record<string, unknown>) => {
  postTo(parent, msg)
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
export const dragStart = (label: string, ref?: string) => post({ kind: 'drag_start', label, ref })
export const dragEnd = () => post({ kind: 'drag_end' })
export const go = (route: unknown) => post({ kind: 'go', route })
export const open = (url: string) => post({ kind: 'open', url })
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

export function connect(h: Handlers): void {
  window.addEventListener('message', (e) => {
    if (e.source !== parent) return
    const m = (e.data ?? {}) as Record<string, unknown>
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
      case 'result': {
        if (!w) break
        waiting.delete(m.seq as number)
        const err = m.error as { message?: string; code?: string } | undefined
        if (m.ok) w.resolve(m.value)
        else w.reject(new HostError(err?.message ?? 'error', err?.code ?? 'error'))
        break
      }
    }
  })
  forwardKeys()
  post({ kind: 'ready' })
}
