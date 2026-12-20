// 바탕화면의 AI 비서 창과 데스크톱 사이. 창 밖에서는(고정 자료 · 시험) 창의 `tting-task-manager-desk` 이벤트로 데스크톱이 보낼 것을 넣는다.
import { inTauri, onShellEvent, shell } from '../api'

export type DeskEvent =
  /** 다른 앱을 쓰는 중의 ⌘ · Ctrl 누름. 누른 시간(ms)은 데스크톱이 센다 */
  | { kind: 'hold'; on: 'down' | 'up' | 'cancel'; ms: number }
  | { kind: 'shown'; shown: boolean }
  /** 비서가 나와 있는 동안 다른 앱에서 누른 Esc */
  | { kind: 'escape' }

export interface HitRect {
  x: number
  y: number
  w: number
  h: number
}

const BROWSER_EVENT = 'tting-task-manager-desk'

export function onDesk(cb: (e: DeskEvent) => void): () => void {
  if (!inTauri) {
    const on = (e: Event) => cb((e as CustomEvent<DeskEvent>).detail)
    window.addEventListener(BROWSER_EVENT, on)
    return () => window.removeEventListener(BROWSER_EVENT, on)
  }
  let off: (() => void) | null = null
  let gone = false
  void onShellEvent<DeskEvent>('tting-task-manager://desk', cb).then((f) => (gone ? f() : (off = f)))
  return () => {
    gone = true
    off?.()
  }
}

export async function deskShown(): Promise<boolean> {
  return (await shell<{ shown: boolean }>('desk_state'))?.shown ?? true
}

export function deskHits(rects: HitRect[]): void {
  void shell('desk_hits', { rects })
}

/** `stay`: 닫아도 쓰던 앱으로 돌아가지 않는다 (tting-task-manager 를 열러 닫을 때) */
export function deskFocus(on: boolean, stay = false): void {
  void shell('desk_focus', { on, stay })
}

export function deskLog(line: string): void {
  void shell('desk_log', { line })
}

export async function deskOpenApp(route?: unknown): Promise<void> {
  await shell('desk_open_app', { route: route ?? null })
}

export function collectHits(root: ParentNode): HitRect[] {
  return [...root.querySelectorAll<HTMLElement>('[data-desk-hit]')]
    .map((el) => el.getBoundingClientRect())
    .filter((r) => r.width > 0 && r.height > 0)
    .map((r) => ({ x: Math.floor(r.left), y: Math.floor(r.top), w: Math.ceil(r.width), h: Math.ceil(r.height) }))
}

export const sameHits = (a: HitRect[], b: HitRect[]): boolean =>
  a.length === b.length &&
  a.every((r, i) => {
    const o = b[i]
    return o !== undefined && r.x === o.x && r.y === o.y && r.w === o.w && r.h === o.h
  })
