// 폴더 · 파일 아이콘 화면 부품: 폴더와 문서 그림, 아이콘 칸, 칸 격자, 경로 줄, 포인터 자리에 뜨는 메뉴.
import * as MenuPrimitive from '@radix-ui/react-dropdown-menu'
import { ChevronRight } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'
import { MenuContent, MenuItem } from './overlay'

/** 폴더 그림. `mark` 는 앞판 가운데에 얹는 이모지나 아이콘 */
export function FolderGlyph({ mark, small, className }: { mark?: React.ReactNode; small?: boolean; className?: string }) {
  return (
    <span aria-hidden className={cn('relative inline-flex shrink-0', small ? 'h-4 w-5' : 'h-[52px] w-16', className)}>
      <svg viewBox="0 0 64 52" className="size-full">
        <path d="M4 9a5 5 0 0 1 5-5h14l6 6h26a5 5 0 0 1 5 5v28a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z" fill="var(--folder)" />
        <path d="M4 19a4 4 0 0 1 4-4h48a4 4 0 0 1 4 4v24a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z" fill="var(--folder-front)" />
      </svg>
      {mark && !small ? (
        <span className="absolute inset-x-0 top-[15px] bottom-1 flex items-center justify-center text-title leading-none text-ink [&_svg]:size-5 [&_svg]:stroke-ink">
          {mark}
        </span>
      ) : null}
    </span>
  )
}

export type FileTone = 'idle' | 'ink' | 'warn' | 'ok' | 'done'
const RING: Record<FileTone, string> = { idle: 'var(--ink2)', ink: 'var(--ink)', warn: 'var(--warn)', ok: 'var(--ok)', done: 'var(--task-done)' }

/** 문서 그림. `tone` 이 있으면 할 일(상태 고리), 없으면 글 줄 */
export function FileGlyph({ tone, dashed, small, className }: { tone?: FileTone; dashed?: boolean; small?: boolean; className?: string }) {
  return (
    <span aria-hidden className={cn('inline-flex shrink-0', small ? 'h-4 w-5' : 'h-[52px] w-16', className)}>
      <svg viewBox="0 0 64 52" className="size-full">
        <path d="M16 5a3 3 0 0 1 3-3h19l10 10v35a3 3 0 0 1-3 3H19a3 3 0 0 1-3-3z" fill="var(--panel)" stroke="var(--input)" strokeWidth="1.5" />
        <path d="M38 2v10h10" fill="none" stroke="var(--input)" strokeWidth="1.5" />
        {tone ? (
          <circle cx="32" cy="30" r="7" fill="none" stroke={RING[tone]} strokeWidth="3" strokeDasharray={dashed ? '4 3' : undefined} />
        ) : (
          <path d="M22 21h20M22 28h20M22 35h13" stroke="var(--ink2)" strokeWidth="2" />
        )}
      </svg>
    </span>
  )
}

/** 칸 번호로 놓는 아이콘 격자. 폭에 들어가는 칸 수를 재서 `children` 에 준다 */
export function IconGrid({ children, className, ...p }: Omit<React.ComponentProps<'div'>, 'children'> & { children: (columns: number) => React.ReactNode }) {
  const ref = React.useRef<HTMLDivElement>(null)
  const [columns, setColumns] = React.useState(0)
  React.useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const measure = () => setColumns(Math.max(1, Math.floor(el.clientWidth / iconCell(el).width)))
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  return (
    <div
      ref={ref}
      data-columns={columns || undefined}
      className={cn('grid content-start justify-start', className)}
      style={{ gridTemplateColumns: `repeat(${columns || 1}, var(--spacing-icon-cell))`, gridAutoRows: 'var(--spacing-icon-row)' }}
      {...p}
    >
      {columns ? children(columns) : null}
    </div>
  )
}

/** 아이콘 한 칸의 크기 (px). 놓은 자리를 칸 번호로 바꿀 때 쓴다 */
export function iconCell(el: Element): { width: number; height: number } {
  const css = getComputedStyle(el)
  const px = (name: string, fallback: number) => Number.parseFloat(css.getPropertyValue(name)) || fallback
  return { width: px('--spacing-icon-cell', 112), height: px('--spacing-icon-row', 124) }
}

/** 아이콘 한 칸: 그림 · 이름 · 한 줄 설명. 두 번 누르기 · 우클릭 · 끌기는 받는 쪽이 건다 */
export function IconTile({
  glyph,
  label,
  sub,
  badge,
  selected,
  over,
  cell,
  className,
  ...p
}: Omit<React.ComponentProps<'div'>, 'children'> & {
  glyph: React.ReactNode
  label: React.ReactNode
  sub?: React.ReactNode
  badge?: React.ReactNode
  selected?: boolean
  /** 끌어 온 것이 위에 있다 */
  over?: boolean
  cell?: { x: number; y: number }
}) {
  return (
    <div
      role="button"
      aria-pressed={selected}
      className={cn(
        'flex min-w-0 cursor-default flex-col items-center gap-1 rounded-lg px-1.5 pt-2.5 pb-1.5 text-center outline-none select-none',
        selected ? 'bg-selected' : 'hover:bg-hover',
        over && 'bg-accent-soft ring-2 ring-ring',
        'focus-visible:ring-2 focus-visible:ring-ring',
        className,
      )}
      style={cell ? { gridColumnStart: cell.x + 1, gridRowStart: cell.y + 1 } : undefined}
      {...p}
    >
      <span className="relative inline-flex">
        {glyph}
        {badge ? <span className="absolute -top-1 -right-1.5">{badge}</span> : null}
      </span>
      <span className="line-clamp-2 w-full text-meta leading-tight font-medium break-words text-ink">{label}</span>
      {sub ? <span className="w-full truncate text-min text-ink2">{sub}</span> : null}
    </div>
  )
}

export interface Crumb {
  key: string
  label: React.ReactNode
  onClick: () => void
  /** 끌어 온 것을 이 자리로 옮길 때 */
  drop?: Pick<React.ComponentProps<'button'>, 'onDragOver' | 'onDragLeave' | 'onDrop'> & { over?: boolean }
}

/**
 * 제목 옆의 작은 경로 줄: 마디마다 앞에 `›` 가 있고 마지막 것이 지금 자리다.
 * 자리가 모자라면 처음과 지금 자리만 남기고 가운데를 `…`(누르면 감춘 마디 목록)로 접는다.
 */
export function Crumbs({ items, className, moreLabel, 'aria-label': ariaLabel }: { items: Crumb[]; className?: string; moreLabel: string; 'aria-label': string }) {
  const nav = React.useRef<HTMLElement>(null)
  const full = React.useRef<HTMLSpanElement>(null)
  const [folded, setFolded] = React.useState(false)
  const key = items.map((i) => i.key).join()
  React.useLayoutEffect(() => {
    const [box, text] = [nav.current, full.current]
    if (!box || !text) return
    const measure = () => setFolded(items.length > 2 && text.offsetWidth > box.clientWidth)
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(box)
    ro.observe(text)
    return () => ro.disconnect()
  }, [key])
  const step = <ChevronRight aria-hidden className="size-3.5 shrink-0 text-ink2" />
  const crumb = (c: Crumb, current: boolean) => {
    const { over, ...drop } = c.drop ?? {}
    return (
      <React.Fragment key={c.key}>
        {step}
        <button
          type="button"
          aria-current={current ? 'page' : undefined}
          onClick={c.onClick}
          className={cn(
            'min-w-0 cursor-default truncate rounded-md px-1 py-0.5 hover:bg-hover',
            current ? 'font-semibold text-ink' : 'text-ink2 hover:text-ink',
            over && 'bg-accent-soft ring-2 ring-ring',
          )}
          {...drop}
        >
          {c.label}
        </button>
      </React.Fragment>
    )
  }
  const last = items.length - 1
  return (
    <nav ref={nav} aria-label={ariaLabel} className={cn('relative flex min-w-0 flex-1 items-center gap-0.5 text-meta', className)}>
      <span ref={full} aria-hidden className="pointer-events-none invisible absolute flex items-center gap-0.5 whitespace-nowrap">
        {items.map((c, i) => (
          <React.Fragment key={c.key}>
            {step}
            <span className={cn('px-1', i === last && 'font-semibold')}>{c.label}</span>
          </React.Fragment>
        ))}
      </span>
      {folded ? (
        <>
          {crumb(items[0]!, false)}
          {step}
          <MenuPrimitive.Root>
            <MenuPrimitive.Trigger aria-label={moreLabel} className="shrink-0 cursor-default rounded-md px-1 py-0.5 text-ink2 hover:bg-hover hover:text-ink">
              …
            </MenuPrimitive.Trigger>
            <MenuContent align="start">
              {items.slice(1, last).map((c) => (
                <MenuItem key={c.key} onSelect={c.onClick}>
                  {c.label}
                </MenuItem>
              ))}
            </MenuContent>
          </MenuPrimitive.Root>
          {crumb(items[last]!, true)}
        </>
      ) : (
        items.map((c, i) => crumb(c, i === last))
      )}
    </nav>
  )
}

/** 포인터 자리(창 좌표)에 뜨는 메뉴. 닫히면 `onClose` */
export function PointMenu({ at, onClose, children, ...p }: { at: { x: number; y: number }; onClose: () => void; children: React.ReactNode } & Omit<React.ComponentProps<typeof MenuContent>, 'children'>) {
  return (
    <MenuPrimitive.Root open onOpenChange={(o) => !o && onClose()}>
      <MenuPrimitive.Trigger asChild>
        <span aria-hidden className="pointer-events-none fixed size-0" style={{ left: at.x, top: at.y }} />
      </MenuPrimitive.Trigger>
      <MenuContent align="start" sideOffset={0} {...p}>
        {children}
      </MenuContent>
    </MenuPrimitive.Root>
  )
}
