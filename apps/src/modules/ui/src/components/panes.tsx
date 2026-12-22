// 나눠 놓은 패인들. 배치(pane-tree.ts)에서 자리를 계산해 한 층에 놓는다: 나누거나 옮겨도 패인이 새로 만들어지지 않아 스크롤과 쓰던 글이 남는다.
import * as React from 'react'
import { cn } from '../lib/cn'
import { type DropZone, type PaneDrag, paneDragProps, paneDragStart, usePaneDrag, usePaneDrop } from '../lib/pane-drag'
import { dropZone, hasPane, isLeaf, movePane, PANE_MIN, type PaneEdge, paneLeaves, paneMinSize, type PaneNode, type PaneRect, type PaneSide, type PaneSize, placePanes, replacePane, resizePanes, splitPane, swapPanes } from '../lib/pane-tree'

/** 키보드로 경계를 한 번 옮기는 거리 (px) */
const STEP = 24
/** 제 칸의 가장자리에 놓으려면 끌기 시작한 곳에서 이만큼은 와야 한다 (px): 제목 줄을 잡았다가 그 자리에 놓은 것은 나누기가 아니다 */
const OWN_REACH = 80
const ACROSS: Record<PaneSide, PaneSide> = { left: 'right', right: 'left', top: 'bottom', bottom: 'top' }

export interface PaneControl {
  rect: PaneRect
  many: boolean
  selected: boolean
  /** 화면에 보인다 (하나만 볼 때 나머지는 감춘다) */
  shown: boolean
  /** 제목 줄에 붙인다: 끌어서 옮긴다 */
  grip: (info?: Omit<PaneDrag, 'open'>) => Partial<ReturnType<typeof paneDragProps>>
}

export interface PaneLabels {
  resize: string
  /** 가장자리에 놓기 · 가운데에 놓기(있던 패인 · 목록에서 끌어온 것) */
  insert: string
  swap: string
  open: string
  /** 칸 제목 줄을 끄는 동안 끌려 가는 카드에 적는 한 줄 */
  moving?: string
}

/** 칸을 제 가장자리에 놓을 때 남는 자리에 열 것과, 놓을 자리에 덧붙일 한 줄 */
export interface PaneBeside {
  open: string
  note?: string
}

const SIDES: Record<PaneSide, string> = { left: 'inset-y-0 left-0 w-1/2', right: 'inset-y-0 right-0 w-1/2', top: 'inset-x-0 top-0 h-1/2', bottom: 'inset-x-0 bottom-0 h-1/2' }

export function PaneGrid({
  tree,
  onTree,
  selected,
  onSelect,
  only,
  min = PANE_MIN,
  accepts,
  beside,
  note,
  labels,
  children,
  className,
}: {
  tree: PaneNode
  /** `opened` 는 끌어 놓아 연 것, `detail` 은 끌기 시작한 곳이 실은 값 */
  onTree: (next: PaneNode, opened?: string, detail?: string) => void
  selected: string
  onSelect: (open: string) => void
  only?: string | null
  min?: PaneSize
  /** 목록에서 끌어온 것을 받을지 */
  accepts?: (open: string) => boolean
  /** 칸을 제 가장자리에 끌어 놓으면 그쪽으로 가고, 남는 자리에 이것이 열린다. 없거나 이미 열려 있으면 제 칸 위에는 놓지 못한다 */
  beside?: (open: string) => PaneBeside | null
  /** 놓을 자리에 덧붙일 한 줄 (놓으면 함께 바뀌는 것) */
  note?: (open: string) => string | null | undefined
  labels: PaneLabels
  children: (open: string, pane: PaneControl) => React.ReactNode
  className?: string
}) {
  const box = React.useRef<HTMLDivElement>(null)
  const [size, setSize] = React.useState({ w: 0, h: 0 })
  React.useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const set = (w: number, h: number) => setSize((s) => (s.w === w && s.h === h ? s : { w, h }))
    set(el.clientWidth, el.clientHeight)
    // 확대하면 칸의 실제 크기가 소수라, 반올림한 clientWidth 로 안을 채우면 넘쳐서 스크롤 막대가 생겼다 사라지기를 되풀이한다: 내림한다
    const ro = new ResizeObserver(([e]) => e && set(Math.floor(e.contentRect.width), Math.floor(e.contentRect.height)))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const pressing = React.useRef(false)
  /** 지금 고른 칸과, 누르기 시작할 때 고른 칸 */
  const now = React.useRef(selected)
  now.current = selected
  const before = React.useRef(selected)
  React.useEffect(() => {
    const up = () => window.setTimeout(() => (pressing.current = false))
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
    return () => {
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
    }
  }, [])
  const drag = usePaneDrag()
  const dragging = drag?.open ?? null
  const taken = dragging && (hasPane(tree, dragging) || accepts?.(dragging)) ? dragging : null
  const extra = taken ? note?.(taken) : null
  const solo = only && hasPane(tree, only) ? only : null
  const least = paneMinSize(tree, min)
  const full: PaneRect = { x: 0, y: 0, w: size.w, h: size.h }
  // 가장 작은 크기로도 다 들어가지 않으면 옆 · 아래로 넘겨 본다
  const area: PaneRect = solo ? full : { ...full, w: Math.max(size.w, least.w), h: Math.max(size.h, least.h) }
  const { panes, edges } = placePanes(tree, area, min)
  const many = !isLeaf(tree)
  const mateOf = (open: string) => {
    const m = beside?.(open)
    return m && m.open !== open && !hasPane(tree, m.open) ? m : null
  }
  const drop = (target: string, zone: DropZone, { open: o, detail }: PaneDrag) => {
    if (o === target) {
      const mate = mateOf(o)
      // 놓은 쪽에 이 칸이 가고, 맞은편에 남는 자리가 열린다
      if (mate && zone !== 'center') onTree(splitPane(tree, o, mate.open, ACROSS[zone]), o, detail)
      return
    }
    if (hasPane(tree, o)) return onTree(zone === 'center' ? swapPanes(tree, o, target) : movePane(tree, o, target, zone), o, detail)
    onTree(zone === 'center' ? replacePane(tree, target, o) : splitPane(tree, target, o, zone), o, detail)
  }
  return (
    <div ref={box} data-panes={paneLeaves(tree).length} className={cn('relative size-full', solo ? 'overflow-hidden' : 'overflow-auto', className)}>
      <div className="relative" style={{ width: area.w, height: area.h }}>
        {/* 자리가 바뀌어도 순서는 그대로 둔다: DOM 을 옮기면 iframe 이 다시 읽힌다 */}
        {[...panes.keys()].sort().map((open) => {
          const rect = solo ? full : panes.get(open)!
          const shown = !solo || open === solo
          const on = open === selected
          const mate = mateOf(open)
          return (
            <section
              key={open}
              data-pane={open}
              data-selected={many && on ? '' : undefined}
              hidden={!shown}
              className="@container/pane absolute bg-bg"
              style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
              // 누르는 순간 고르면 입력이 옮겨 오며 자리가 밀려 누르던 단추를 놓친다: 다 누른 뒤에 고른다
              onPointerDownCapture={() => ((pressing.current = true), (before.current = now.current))}
              onClickCapture={(e) => {
                pressing.current = false
                // 누르는 동안 안의 단추가 다른 칸을 골랐으면(탭) 되돌리지 않는다. 자판으로 누른 것은 누르기 시작이 없다
                if (!on && (!e.detail || before.current === now.current)) onSelect(open)
              }}
              onFocusCapture={() => !on && !pressing.current && onSelect(open)}
            >
              {children(open, { rect, many, selected: on, shown, grip: (info) => ((many || mate) && !solo ? paneDragProps(open, info && { hint: labels.moving, ...info }) : {}) })}
              {many && on && !solo ? <div aria-hidden className="pointer-events-none absolute inset-0 z-20 border-2 border-ink" /> : null}
              {/* 떠난 자리는 흐려진다. 안의 iframe 이 끌기를 가로채지 않게 덮는다 */}
              {taken === open ? <div aria-hidden data-testid="pane-leaving" className="absolute inset-0 z-30 bg-bg/60" /> : null}
              {taken && taken !== open ? <DropTarget insert={labels.insert} center={hasPane(tree, taken) ? labels.swap : labels.open} note={extra} onDrop={(z, d) => drop(open, z, d)} /> : null}
              {taken === open && mate ? <DropTarget own insert={labels.insert} note={mate.note} onDrop={(z, d) => drop(open, z, d)} /> : null}
            </section>
          )
        })}
        {solo ? null : edges.map((e) => <Handle key={`${e.path.join('.')}:${e.at}`} edge={e} label={labels.resize} onMove={(from, d) => onTree(resizePanes(from, e, d, area, min))} tree={tree} />)}
      </div>
    </div>
  )
}

function DropTarget({ own, insert, center, note, onDrop }: { own?: boolean; insert: string; center?: string; note?: string | null; onDrop: (zone: DropZone, drag: PaneDrag) => void }) {
  const el = React.useRef<HTMLDivElement | null>(null)
  const { ref, zone } = usePaneDrop<HTMLDivElement>(
    true,
    (z, d) => onDrop(z as DropZone, d),
    (at) => {
      const r = el.current?.getBoundingClientRect()
      if (!r) return null
      const z = dropZone(at.x - r.left, at.y - r.top, { w: r.width, h: r.height })
      if (!own) return z
      // 제 칸에는 가장자리만 있고, 끌기 시작한 곳 가까이에서는 받지 않는다
      const from = paneDragStart()
      return z === 'center' || (from && Math.hypot(at.x - from.x, at.y - from.y) < OWN_REACH) ? null : z
    },
  )
  const set = React.useCallback((n: HTMLDivElement | null) => ((el.current = n), ref(n)), [ref])
  return (
    <div ref={set} data-testid="pane-drop" data-own={own ? '' : undefined} className="absolute inset-0 z-30">
      {zone ? (
        <div data-zone={zone} className={cn('pointer-events-none absolute flex flex-col items-center justify-center gap-1 rounded-md border-2 border-dashed border-accent bg-accent-soft/60 p-2', zone === 'center' ? 'inset-0' : SIDES[zone as PaneSide])}>
          <span className="max-w-full truncate rounded-md bg-ink px-2 py-1 text-meta text-bg">{zone === 'center' ? center : insert}</span>
          {note ? <span className="max-w-full truncate rounded-md bg-bg px-2 py-0.5 text-min text-ink2">{note}</span> : null}
        </div>
      ) : null}
    </div>
  )
}

function Handle({ edge, label, tree, onMove }: { edge: PaneEdge; label: string; tree: PaneNode; onMove: (from: PaneNode, delta: number) => void }) {
  const start = React.useRef<{ at: number; tree: PaneNode } | null>(null)
  const row = edge.split === 'row'
  const pos = (e: React.PointerEvent) => (row ? e.clientX : e.clientY)
  const r = edge.rect
  return (
    <div
      role="separator"
      aria-label={label}
      aria-orientation={row ? 'vertical' : 'horizontal'}
      tabIndex={0}
      className="group absolute z-10 touch-none bg-line outline-none hover:bg-ring focus-visible:bg-ring"
      style={{ left: r.x, top: r.y, width: r.w, height: r.h }}
      onPointerDown={(e) => {
        if (e.button !== 0) return
        e.preventDefault()
        e.currentTarget.setPointerCapture(e.pointerId)
        start.current = { at: pos(e), tree }
      }}
      onPointerMove={(e) => start.current && onMove(start.current.tree, pos(e) - start.current.at)}
      onPointerUp={() => (start.current = null)}
      onPointerCancel={() => (start.current = null)}
      onKeyDown={(e) => {
        const back = row ? 'ArrowLeft' : 'ArrowUp'
        const on = row ? 'ArrowRight' : 'ArrowDown'
        if (e.key !== back && e.key !== on) return
        e.preventDefault()
        onMove(tree, e.key === on ? STEP : -STEP)
      }}
    >
      {/* 선은 1px 이고 잡는 곳은 넓다 */}
      <span aria-hidden className={cn('absolute', row ? '-inset-x-1.5 inset-y-0 cursor-col-resize' : 'inset-x-0 -inset-y-1.5 cursor-row-resize')} />
      <span
        aria-hidden
        className={cn('pointer-events-none absolute rounded-full bg-ring opacity-50 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100', row ? 'top-1/2 -left-px h-9 w-[3px] -translate-y-1/2' : '-top-px left-1/2 h-[3px] w-9 -translate-x-1/2')}
      />
    </div>
  )
}
