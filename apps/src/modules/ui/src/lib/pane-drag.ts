// 끌어서 놓기: 칸으로 (패인 제목 줄 · 탭 · 목록 줄 · 카드), 그리고 폴더 · 페이지 · 보드의 칸으로.
// 브라우저의 끌어 놓기를 쓰지 않고 포인터 이벤트로 한다: WebKit 은 끌어 놓기가 끝난 뒤 첫 pointerdown 을 내지 않아, 끌고 난 직후 메뉴와 경계 손잡이가 한 번 먹지 않는다.
import * as React from 'react'
import { dropZone, type PaneSide } from './pane-tree'

/** 이만큼 움직여야 끌기다 (px). 그 전에 떼면 누른 것이다 */
const THRESHOLD = 5
/** 마우스에서 끌려 가는 카드까지의 거리 (px) */
const GHOST_GAP = 14
/** 스크롤되는 곳의 끝에서 이만큼 안에 마우스가 있으면 그쪽으로 흘린다 (px) */
const EDGE = 28
const EDGE_STEP = 10
/** 누르면 제 일을 하는 것: 그 위에서 시작한 누르기는 바깥의 것을 끌지 않는다 */
const PRESSABLE = 'button, a, input, textarea, select, summary, [role="button"], [role="tab"], [role="menuitem"], [contenteditable="true"]'

export type DropZone = PaneSide | 'center'

export interface PaneDrag {
  /** 놓으면 열릴 것의 이름 (`chat:<세션>` · `run:<id>` …) */
  open: string
  /** 끌려 가는 카드에 적는 이름과 한 줄 */
  title?: string
  hint?: string
  /** 놓은 곳에 그대로 전하는 값 (열 파일 등) */
  detail?: string
}

export interface DragPoint {
  x: number
  y: number
}
/** 놓을 자리의 이름. 받지 않으면 null 이고, 그 바깥의 놓을 곳이 이어서 답한다 */
type ZoneAt = (at: DragPoint, drag: PaneDrag) => string | null
interface Target {
  zoneAt: ZoneAt
  onDrop: (zone: string, drag: PaneDrag, at: DragPoint) => void
}

let dragging: PaneDrag | null = null
let pointer: DragPoint = { x: 0, y: 0 }
/** 끌기가 시작된 자리 */
let origin: DragPoint | null = null
let over: { el: Element; zone: string } | null = null
/** 마지막 끌기가 떼어서 끝났는가 (Esc · 끊김이 아니라) */
let released = false
const targets = new Map<Element, Target>()
const subs = new Set<() => void>()
const notify = () => subs.forEach((f) => f())
const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export const usePaneDrag = (): PaneDrag | null => React.useSyncExternalStore(subscribe, () => dragging)
export const usePaneDragging = (): string | null => usePaneDrag()?.open ?? null

let ghost: HTMLElement | null = null
const place = (x: number, y: number) => ghost && (ghost.style.transform = `translate(${x + GHOST_GAP}px, ${y + GHOST_GAP}px) rotate(-2deg)`)
function showGhost(d: PaneDrag, x: number, y: number) {
  if (!d.title) return
  const el = document.createElement('div')
  el.dataset.paneGhost = d.open
  el.setAttribute('aria-hidden', 'true')
  el.className = 'pointer-events-none fixed top-0 left-0 z-50 max-w-pane-md rounded-lg border border-line bg-bg px-3 py-2 shadow-pop'
  const title = document.createElement('div')
  title.className = 'truncate text-sub font-semibold text-ink'
  title.textContent = d.title
  el.append(title)
  if (d.hint) {
    const hint = document.createElement('div')
    hint.className = 'truncate text-meta text-ink2'
    hint.textContent = d.hint
    el.append(hint)
  }
  document.body.append(el)
  ghost = el
  place(x, y)
}

/** 마우스 아래에서 놓을 수 있는 곳과 그 안의 자리 */
function targetAt(at: DragPoint): typeof over {
  for (let el = document.elementFromPoint(at.x, at.y); el && dragging; el = el.parentElement) {
    const zone = targets.get(el)?.zoneAt(at, dragging)
    if (zone != null) return { el, zone }
  }
  return null
}

const toEdge = (v: number, from: number, to: number) => (v < from + EDGE ? -EDGE_STEP : v > to - EDGE ? EDGE_STEP : 0)
/** 마우스가 스크롤되는 곳의 끝에 있으면 한 걸음 흘린다. 움직였으면 참 */
function scrollEdge(at: DragPoint): boolean {
  for (let el = document.elementFromPoint(at.x, at.y); el; el = el.parentElement) {
    const { overflowX, overflowY } = getComputedStyle(el)
    const [across, down] = [/auto|scroll/.test(overflowX) && el.scrollWidth > el.clientWidth, /auto|scroll/.test(overflowY) && el.scrollHeight > el.clientHeight]
    if (!across && !down) continue
    const r = el.getBoundingClientRect()
    const [left, top] = [el.scrollLeft, el.scrollTop]
    if (across) el.scrollLeft += toEdge(at.x, r.left, r.right)
    if (down) el.scrollTop += toEdge(at.y, r.top, r.bottom)
    if (el.scrollLeft !== left || el.scrollTop !== top) return true
  }
  return false
}

let scrolling = 0
function track(at: DragPoint) {
  pointer = at
  place(at.x, at.y)
  const next = targetAt(at)
  if (next?.el !== over?.el || next?.zone !== over?.zone) {
    over = next
    notify()
  }
  cancelAnimationFrame(scrolling)
  // 마우스를 끝에 두고 가만히 있어도 계속 흐른다
  scrolling = requestAnimationFrame(() => dragging && scrollEdge(at) && track(at))
}

function begin(d: PaneDrag, at: DragPoint) {
  released = false
  dragging = d
  pointer = at
  origin = at
  document.documentElement.dataset.paneDragging = ''
  window.getSelection()?.removeAllRanges()
  showGhost(d, at.x, at.y)
  notify()
}

let stop: (() => void) | null = null
function end() {
  stop?.()
  stop = null
  if (scrolling) cancelAnimationFrame(scrolling)
  scrolling = 0
  ghost?.remove()
  ghost = null
  if (typeof document !== 'undefined') delete document.documentElement.dataset.paneDragging
  origin = null
  if (!dragging && !over) return
  dragging = null
  over = null
  notify()
}

/** 지금 끌기가 시작된 자리. 끌고 있지 않으면 null */
export const paneDragStart = (): DragPoint | null => origin

/** 끌기를 끝낸다. 놓을 곳 위였으면 거기에 놓는다 */
function finish(drop: boolean) {
  const [d, to, at] = [dragging, over, pointer]
  const t = drop && to ? targets.get(to.el) : undefined
  released = drop
  end()
  if (d && to && t) t.onDrop(to.zone, d, at)
}

/** 끌고 나서 뗄 때 브라우저가 내는 click 한 번을 삼킨다: 끌던 카드 · 탭이 눌린 것이 된다 */
function swallowClick() {
  const done = () => window.removeEventListener('click', eat, true)
  const eat = (e: Event) => {
    e.stopPropagation()
    e.preventDefault()
    done()
  }
  window.addEventListener('click', eat, true)
  // 놓은 곳이 달라 click 이 나지 않았으면 다음 누르기를 삼키지 않게 거둔다
  window.setTimeout(done)
}

/** 누른 채로 그만뒀을 때: click 은 뗄 때 나므로 그때 삼킨다 */
function swallowRelease() {
  const off = () => {
    window.removeEventListener('pointerup', up, true)
    window.removeEventListener('pointerdown', off, true)
  }
  const up = () => (off(), swallowClick())
  window.addEventListener('pointerup', up, true)
  window.addEventListener('pointerdown', off, true)
}

let claimed: Event | null = null

/** 끌 수 있는 것에 붙이는 속성 */
export const paneDragProps = (open: string, info?: Omit<PaneDrag, 'open'>) => ({
  'data-pane-drag': open,
  // 안의 그림 · 고른 글을 브라우저가 끌고 나가지 않게 한다
  onDragStart: (e: React.DragEvent) => e.preventDefault(),
  onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
    // 끌 수 있는 것 안에 또 끌 수 있는 것이 있으면(제목 줄 안의 탭) 안쪽 것이 먼저 잡는다
    if (e.button !== 0 || !e.isPrimary || claimed === e.nativeEvent) return
    const src = e.currentTarget
    const inner = (e.target as Element).closest?.(PRESSABLE)
    if (inner && inner !== src && src.contains(inner)) return
    claimed = e.nativeEvent
    end()
    const [id, x0, y0] = [e.pointerId, e.clientX, e.clientY]
    let on = false
    const noSelect = (ev: Event) => ev.preventDefault()
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== id) return
      if (!on) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < THRESHOLD) return
        on = true
        // 안의 iframe 위를 지나도 움직임이 계속 온다
        try {
          src.setPointerCapture(id)
        } catch {
          // 그사이 사라진 요소다: 칸을 덮은 놓을 자리가 iframe 을 가린다
        }
        begin({ open, ...info }, { x: ev.clientX, y: ev.clientY })
      }
      track({ x: ev.clientX, y: ev.clientY })
    }
    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== id) return
      if (on && ev.type === 'pointerup') swallowClick()
      if (on && ev.type === 'pointerup') track({ x: ev.clientX, y: ev.clientY })
      finish(on && ev.type === 'pointerup')
    }
    const key = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape' || !on) return
      ev.preventDefault()
      ev.stopPropagation()
      swallowRelease()
      finish(false)
    }
    window.addEventListener('pointermove', move, true)
    window.addEventListener('pointerup', up, true)
    window.addEventListener('pointercancel', up, true)
    window.addEventListener('keydown', key, true)
    document.addEventListener('selectstart', noSelect, true)
    stop = () => {
      window.removeEventListener('pointermove', move, true)
      window.removeEventListener('pointerup', up, true)
      window.removeEventListener('pointercancel', up, true)
      window.removeEventListener('keydown', key, true)
      document.removeEventListener('selectstart', noSelect, true)
    }
  },
})

export type PaneDragProps = ReturnType<typeof paneDragProps>

export const endPaneDrag = (): void => end()

/** 다른 문서(플러그인 칸)에서 온 끌기를 이 문서에서 잇는다. 자리는 이 문서의 것이고, `end(null)` 은 놓지 않고 끝낸다 */
export const remoteDrag = {
  move(d: PaneDrag, at: DragPoint): void {
    if (dragging?.open !== d.open) {
      end()
      begin(d, at)
    }
    track(at)
  },
  end(at: DragPoint | null): void {
    if (at && dragging) track(at)
    finish(!!at)
  },
}

/** 끄는 것과 그 자리를 본다. 끝나면 drag 가 null 이고, 떼어서 끝났을 때만 자리가 있다 */
export function watchPaneDrag(f: (drag: PaneDrag | null, at: DragPoint | null) => void): () => void {
  let was: PaneDrag | null = null
  const move = (e: PointerEvent) => dragging && f(dragging, { x: e.clientX, y: e.clientY })
  const off = subscribe(() => {
    if (was && !dragging) f(null, released ? pointer : null)
    was = dragging
  })
  window.addEventListener('pointermove', move)
  return () => {
    off()
    window.removeEventListener('pointermove', move)
  }
}

const edges =
  (el: Element, zones: boolean): ZoneAt =>
  (at) => {
    if (!zones) return 'center'
    const r = el.getBoundingClientRect()
    return dropZone(at.x - r.left, at.y - r.top, { w: r.width, h: r.height })
  }

/**
 * 끌어 온 것을 받는 곳. `ref` 를 붙인 요소 위에서 떼면 `onDrop` 이 불리고, 그 위에 있는 동안 `zone` 이 어느 자리인지 알린다.
 * `on` 이 거짓이면 받지 않는다. `zones` 가 참이면 가장자리와 가운데를 가르고, 함수면 그 함수가 자리의 이름을 정한다.
 */
export function usePaneDrop<T extends HTMLElement>(on: boolean, onDrop: (zone: DropZone, drag: PaneDrag) => void, zones?: boolean): { ref: (el: T | null) => void; zone: DropZone | null }
export function usePaneDrop<T extends HTMLElement>(
  on: boolean,
  onDrop: (zone: string, drag: PaneDrag, at: DragPoint) => void,
  zones: ZoneAt,
): { ref: (el: T | null) => void; zone: string | null }
export function usePaneDrop<T extends HTMLElement>(
  on: boolean,
  onDrop: ((zone: DropZone, drag: PaneDrag) => void) | ((zone: string, drag: PaneDrag, at: DragPoint) => void),
  zones: boolean | ZoneAt = false,
): { ref: (el: T | null) => void; zone: string | null } {
  const [el, setEl] = React.useState<T | null>(null)
  const latest = React.useRef({ onDrop, zones })
  latest.current = { onDrop, zones }
  React.useEffect(() => {
    if (!el || !on) return
    targets.set(el, {
      zoneAt: (at, d) => {
        const z = latest.current.zones
        return typeof z === 'function' ? z(at, d) : edges(el, z)(at, d)
      },
      onDrop: (zone, d, at) => (latest.current.onDrop as Target['onDrop'])(zone, d, at),
    })
    return () => {
      targets.delete(el)
      if (over?.el !== el) return
      over = null
      notify()
    }
  }, [el, on])
  const zone = React.useSyncExternalStore(subscribe, () => (el && over?.el === el ? over.zone : null))
  return { ref: setEl, zone }
}
