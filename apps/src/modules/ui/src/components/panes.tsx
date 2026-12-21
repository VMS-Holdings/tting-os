// 나눠 놓은 패인들. 배치(pane-tree.ts)에서 자리를 계산해 한 층에 놓는다: 나누거나 옮겨도 패인이 새로 만들어지지 않아 스크롤과 쓰던 글이 남는다.
import * as React from 'react'
import { cn } from '../lib/cn'
import { endPaneDrag, paneDragProps, usePaneDragging } from '../lib/pane-drag'
import { dropZone, hasPane, isLeaf, movePane, PANE_MIN, type PaneEdge, paneLeaves, paneMinSize, type PaneNode, type PaneRect, type PaneSide, type PaneSize, placePanes, replacePane, resizePanes, splitPane, swapPanes } from '../lib/pane-tree'

/** 키보드로 경계를 한 번 옮기는 거리 (px) */
const STEP = 24

export interface PaneControl {
  rect: PaneRect
  many: boolean
  selected: boolean
  /** 화면에 보인다 (하나만 볼 때 나머지는 감춘다) */
  shown: boolean
  /** 제목 줄에 붙인다: 끌어서 옮긴다 */
  grip: Partial<ReturnType<typeof paneDragProps>>
}

export interface PaneLabels {
  resize: string
  /** 가장자리에 놓기 · 가운데에 놓기(있던 패인 · 목록에서 끌어온 것) */
  insert: string
  swap: string
  open: string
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
  labels,
  children,
  className,
}: {
  tree: PaneNode
  onTree: (next: PaneNode, opened?: string) => void
  selected: string
  onSelect: (open: string) => void
  only?: string | null
  /** 칸 하나의 가장 작은 크기. 안에 든 화면이 다 보일 만큼 */
  min?: PaneSize
  /** 목록에서 끌어온 것을 받을지 */
  accepts?: (open: string) => boolean
  labels: PaneLabels
  children: (open: string, pane: PaneControl) => React.ReactNode
  className?: string
}) {
  const box = React.useRef<HTMLDivElement>(null)
  const [size, setSize] = React.useState({ w: 0, h: 0 })
  React.useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const read = () => setSize({ w: el.clientWidth, h: el.clientHeight })
    read()
    const ro = new ResizeObserver(read)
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
  const dragging = usePaneDragging()
  const taken = dragging && (hasPane(tree, dragging) || accepts?.(dragging)) ? dragging : null
  const solo = only && hasPane(tree, only) ? only : null
  const least = paneMinSize(tree, min)
  const full: PaneRect = { x: 0, y: 0, w: size.w, h: size.h }
  // 가장 작은 크기로도 다 들어가지 않으면 옆 · 아래로 넘겨 본다
  const area: PaneRect = solo ? full : { ...full, w: Math.max(size.w, least.w), h: Math.max(size.h, least.h) }
  const { panes, edges } = placePanes(tree, area, min)
  const many = !isLeaf(tree)
  const drop = (target: string, zone: PaneSide | 'center') => {
    const o = taken
    endPaneDrag()
    if (!o || o === target) return
    if (hasPane(tree, o)) return onTree(zone === 'center' ? swapPanes(tree, o, target) : movePane(tree, o, target, zone), o)
    onTree(zone === 'center' ? replacePane(tree, target, o) : splitPane(tree, target, o, zone), o)
  }
  return (
    <div ref={box} data-panes={paneLeaves(tree).length} className={cn('relative size-full', solo ? 'overflow-hidden' : 'overflow-auto', className)}>
      <div className="relative" style={{ width: area.w, height: area.h }}>
        {/* 자리가 바뀌어도 순서는 그대로 둔다: DOM 을 옮기면 iframe 이 다시 읽힌다 */}
        {[...panes.keys()].sort().map((open) => {
          const rect = solo ? full : panes.get(open)!
          const shown = !solo || open === solo
          const on = open === selected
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
              {children(open, { rect, many, selected: on, shown, grip: many && !solo ? paneDragProps(open) : {} })}
              {many && on && !solo ? <div aria-hidden className="pointer-events-none absolute inset-0 z-20 border-2 border-ink" /> : null}
              {taken && taken !== open ? <DropTarget insert={labels.insert} center={hasPane(tree, taken) ? labels.swap : labels.open} onDrop={(z) => drop(open, z)} /> : null}
            </section>
          )
        })}
        {solo ? null : edges.map((e) => <Handle key={`${e.path.join('.')}:${e.at}`} edge={e} label={labels.resize} onMove={(from, d) => onTree(resizePanes(from, e, d, area, min))} tree={tree} />)}
      </div>
    </div>
  )
}

function DropTarget({ insert, center, onDrop }: { insert: string; center: string; onDrop: (zone: PaneSide | 'center') => void }) {
  const [zone, setZone] = React.useState<PaneSide | 'center' | null>(null)
  const at = (e: React.DragEvent) => {
    const r = e.currentTarget.getBoundingClientRect()
    return dropZone(e.clientX - r.left, e.clientY - r.top, { w: r.width, h: r.height })
  }
  return (
    <div
      data-testid="pane-drop"
      className="absolute inset-0 z-30"
      onDragOver={(e) => {
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        setZone(at(e))
      }}
      onDragLeave={() => setZone(null)}
      onDrop={(e) => {
        e.preventDefault()
        onDrop(at(e))
      }}
    >
      {zone ? (
        <div className={cn('pointer-events-none absolute flex items-center justify-center border-2 border-dashed border-accent bg-accent-soft/60', zone === 'center' ? 'inset-0' : SIDES[zone])}>
          <span className="rounded-md bg-ink px-2 py-1 text-meta text-bg">{zone === 'center' ? center : insert}</span>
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
        className={cn('pointer-events-none absolute rounded-full bg-ring opacity-0 transition-opacity group-hover:opacity-100', row ? 'top-1/2 -left-px h-9 w-[3px] -translate-y-1/2' : '-top-px left-1/2 h-[3px] w-9 -translate-x-1/2')}
      />
    </div>
  )
}
