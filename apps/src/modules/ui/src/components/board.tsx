// 칸반 보드 · 칸 · 카드와 타임라인 줄. 끌어 놓기는 HTML5 DnD.
import * as React from 'react'
import { cn } from '../lib/cn'
import { Dot, type Tone } from './basics'

const DRAG_MIME = 'application/x-tting-os-ref'

/** 칸 머리 + 카드당 높이로 정한 보드 높이 범위. 빈 보드가 화면을 다 차지하지 않고, 넘치면 칸 안에서 스크롤한다. */
const BOARD_MIN_H = 160
const BOARD_MAX_H = 440
const BOARD_HEAD_H = 52
const BOARD_CARD_H = 64

/** 칸반 칸을 가로로 늘어놓는 보드. `rows` 는 가장 긴 칸의 카드 수 */
export function KanbanBoard({ rows, className, ...p }: React.ComponentProps<'div'> & { rows: number }) {
  const height = Math.min(BOARD_MAX_H, Math.max(BOARD_MIN_H, BOARD_HEAD_H + rows * BOARD_CARD_H))
  return <div className={cn('grid grid-cols-5 gap-2', className)} style={{ height }} {...p} />
}

export function KanbanColumn({
  title,
  count,
  tone,
  actions,
  onDropRef,
  children,
  footer,
  empty,
  underFloat,
  className,
}: {
  title: React.ReactNode
  count?: number
  tone?: Tone
  actions?: React.ReactNode
  /** 카드가 이 칸에 놓였을 때 */
  onDropRef?: (ref: string) => void
  children?: React.ReactNode
  footer?: React.ReactNode
  /** 비었을 때 문구 */
  empty?: React.ReactNode
  /** 칸 아래쪽 위에 떠 있는 입력이 있다: 카드가 그 뒤로 스크롤되고 마지막 카드는 위로 올라온다 */
  underFloat?: boolean
  className?: string
}) {
  const [over, setOver] = React.useState(false)
  const hasChildren = React.Children.count(children) > 0
  return (
    <section
      className={cn(
        'flex min-h-0 min-w-0 flex-col rounded-lg border bg-sidebar/40 transition-colors',
        over ? 'border-ring bg-selected' : 'border-transparent',
        className,
      )}
      onDragOver={(e) => {
        if (!onDropRef || !e.dataTransfer.types.includes(DRAG_MIME)) return
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        if (!over) setOver(true)
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setOver(false)
      }}
      onDrop={(e) => {
        setOver(false)
        const ref = e.dataTransfer.getData(DRAG_MIME)
        if (ref && onDropRef) {
          e.preventDefault()
          onDropRef(ref)
        }
      }}
    >
      <header className="flex h-9 shrink-0 items-center gap-2 px-2.5">
        {tone ? <Dot tone={tone} /> : null}
        <h3 className="truncate text-sub font-semibold text-ink">{title}</h3>
        {count !== undefined ? <span className="text-meta tabular-nums text-ink2">{count}</span> : null}
        <div className="flex-1" />
        {actions}
      </header>
      <div className={cn('flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto px-1.5', underFloat ? 'pb-float-clear' : 'pb-1.5')}>
        {hasChildren ? children : empty ? <div className="px-1.5 py-3 text-meta text-ink2">{empty}</div> : null}
      </div>
      {footer ? <div className="shrink-0 px-1.5 pb-1.5">{footer}</div> : null}
    </section>
  )
}

export function KanbanCard({
  dragRef,
  title,
  meta,
  menu,
  leading,
  tone,
  selected,
  dimmed,
  className,
  children,
  onKeyDown,
  onDragStart,
  onDragEnd,
  ...p
}: Omit<React.ComponentProps<'div'>, 'title' | 'onDragStart' | 'onDragEnd'> & {
  /** 카드 끌기가 시작될 때 (끌기 자료는 이미 실렸다) */
  onDragStart?: () => void
  onDragEnd?: () => void
  dragRef?: string
  title: React.ReactNode
  /** 제목 아래 한 줄 (출처 · 기한 · 담당) */
  meta?: React.ReactNode
  /** 오른쪽 위 (⋯ 메뉴 등). 클릭은 카드로 번지지 않는다 */
  menu?: React.ReactNode
  /** 왼쪽 (병합 모드 체크) */
  leading?: React.ReactNode
  tone?: Tone
  selected?: boolean
  dimmed?: boolean
}) {
  const [dragging, setDragging] = React.useState(false)
  return (
    <div
      role="button"
      tabIndex={0}
      draggable={!!dragRef}
      onDragStart={(e) => {
        if (!dragRef) return
        e.dataTransfer.setData(DRAG_MIME, dragRef)
        e.dataTransfer.effectAllowed = 'move'
        setDragging(true)
        onDragStart?.()
      }}
      onDragEnd={() => {
        setDragging(false)
        onDragEnd?.()
      }}
      onKeyDown={(e) => {
        if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
          e.preventDefault()
          e.currentTarget.click()
        }
        onKeyDown?.(e)
      }}
      className={cn(
        'group relative flex cursor-default gap-2 rounded-md border bg-panel px-2.5 py-2 shadow-card outline-none transition-colors',
        'hover:border-ring focus-visible:border-ring',
        selected ? 'border-ink' : 'border-line',
        (dragging || dimmed) && 'opacity-50',
        className,
      )}
      {...p}
    >
      {leading ? (
        <div className="pt-0.5" onClick={(e) => e.stopPropagation()}>
          {leading}
        </div>
      ) : null}
      <div className="min-w-0 flex-1">
        <div className="flex items-start gap-1.5">
          {tone ? <Dot tone={tone} className="mt-1.5" /> : null}
          <div className="line-clamp-2 min-w-0 flex-1 text-sub text-ink">{title}</div>
        </div>
        {meta ? <div className="mt-1 flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 text-meta text-ink2">{meta}</div> : null}
        {children}
      </div>
      {menu ? (
        <div
          className="absolute top-1 right-1 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100 has-[[data-state=open]]:opacity-100"
          onClick={(e) => e.stopPropagation()}
        >
          {menu}
        </div>
      ) : null}
    </div>
  )
}


export function TimelineRow({
  time,
  tone = 'idle',
  title,
  detail,
  meta,
  last,
  onClick,
}: {
  time?: React.ReactNode
  tone?: Tone
  title: React.ReactNode
  detail?: React.ReactNode
  meta?: React.ReactNode
  last?: boolean
  onClick?: () => void
}) {
  return (
    <div
      className={cn('group flex gap-3', onClick && 'cursor-default')}
      onClick={onClick}
      role={onClick ? 'button' : undefined}
      tabIndex={onClick ? 0 : undefined}
    >
      <div className="w-12 shrink-0 pt-0.5 text-right text-meta tabular-nums text-ink2 tabular-nums">{time}</div>
      <div className="relative flex w-3 shrink-0 justify-center">
        <Dot tone={tone} className="mt-1.5" />
        {!last ? <span aria-hidden className="absolute top-4 bottom-0 w-px bg-line" /> : null}
      </div>
      <div className={cn('min-w-0 flex-1 pb-4', onClick && 'rounded-md group-hover:bg-hover')}>
        <div className="text-sub text-ink">{title}</div>
        {detail ? <div className="mt-0.5 text-meta text-ink2">{detail}</div> : null}
        {meta ? <div className="mt-1 flex flex-wrap items-center gap-2 text-meta text-ink2">{meta}</div> : null}
      </div>
    </div>
  )
}
