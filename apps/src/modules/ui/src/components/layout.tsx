// 화면 틀 부품: 스크롤 · 크기 조절 칸 · 머리 · 칸 · 사이드바 · 띠 · 빈 상태 · 자리표 · 목록 줄.
import * as ScrollPrimitive from '@radix-ui/react-scroll-area'
import { AlertTriangle, ChevronDown, ChevronRight, Info, X } from 'lucide-react'
import * as React from 'react'
import { Group, Panel, Separator as PanelSeparator, type GroupProps, type PanelImperativeHandle, type PanelProps } from 'react-resizable-panels'
import { cn } from '../lib/cn'
import { Dot, Spinner, type Tone } from './basics'
import { ErrorHelpLink } from './error-help'
import { Tooltip } from './overlay'

/** 높이를 `h-*` · `flex-1` 로 정하든 `max-h-*` 로 막든, 넘친 만큼 스크롤된다 */
export function ScrollArea({
  className,
  children,
  viewportRef,
  horizontal,
  ...p
}: React.ComponentProps<typeof ScrollPrimitive.Root> & { viewportRef?: React.Ref<HTMLDivElement>; horizontal?: boolean }) {
  return (
    <ScrollPrimitive.Root className={cn('relative flex min-h-0 flex-col overflow-hidden', className)} {...p}>
      <ScrollPrimitive.Viewport ref={viewportRef} className="size-full min-h-0 rounded-[inherit] [&>div]:!block">
        {children}
      </ScrollPrimitive.Viewport>
      <ScrollBar />
      {horizontal ? <ScrollBar horizontal /> : null}
      <ScrollPrimitive.Corner />
    </ScrollPrimitive.Root>
  )
}

function ScrollBar({ horizontal }: { horizontal?: boolean }) {
  return (
    <ScrollPrimitive.Scrollbar
      orientation={horizontal ? 'horizontal' : 'vertical'}
      className={cn('flex touch-none p-0.5 select-none', horizontal ? 'h-2.5 flex-col' : 'w-2.5')}
    >
      <ScrollPrimitive.Thumb className="relative flex-1 rounded-full bg-line hover:bg-ring" />
    </ScrollPrimitive.Scrollbar>
  )
}


/** 손잡이를 잡는 폭 (px). 선이 1px 이라 마우스로도 넉넉히 잡게 한다 */
const GRAB = { fine: 12, coarse: 24 }

/** 크기 조절 묶음. 숫자 크기는 px. `storageKey` 를 주면 폭을 localStorage 에 둔다. */
export function Split({
  storageKey,
  className,
  defaultLayout,
  onLayoutChanged,
  ...p
}: GroupProps & { storageKey?: string }) {
  const saved = React.useMemo(() => {
    if (!storageKey) return undefined
    try {
      const raw = localStorage.getItem(`split:${storageKey}`)
      return raw ? (JSON.parse(raw) as GroupProps['defaultLayout']) : undefined
    } catch {
      return undefined
    }
  }, [storageKey])
  return (
    <Group
      className={cn('min-h-0 min-w-0', className)}
      resizeTargetMinimumSize={GRAB}
      {...p}
      defaultLayout={saved ?? defaultLayout}
      onLayoutChanged={(layout, meta) => {
        if (storageKey) localStorage.setItem(`split:${storageKey}`, JSON.stringify(layout))
        onLayoutChanged?.(layout, meta)
      }}
    />
  )
}

/** `panelRef` 로 접고 펴는 손잡이 */
export type SplitPanelHandle = PanelImperativeHandle

export function SplitPanel({ className, ...p }: PanelProps) {
  return <Panel className={cn('min-h-0 min-w-0', className)} {...p} />
}

/** 칸 사이 손잡이. 방향은 묶음을 따른다. 선은 1px 이고, 잡는 곳은 `Split` 의 `resizeTargetMinimumSize` 만큼 넓다. 올리면 굵게 보인다 */
export function ResizeHandle({ className, label, hidden }: { className?: string; label: string; hidden?: boolean }) {
  return (
    <PanelSeparator
      aria-label={label}
      hidden={hidden}
      className={cn(
        'group relative z-10 shrink-0 bg-line outline-none transition-colors',
        'aria-[orientation=vertical]:w-px aria-[orientation=horizontal]:h-px',
        'after:pointer-events-none after:absolute after:rounded-full after:transition-colors',
        'aria-[orientation=vertical]:after:inset-y-0 aria-[orientation=vertical]:after:-left-px aria-[orientation=vertical]:after:w-[3px]',
        'aria-[orientation=horizontal]:after:inset-x-0 aria-[orientation=horizontal]:after:-top-px aria-[orientation=horizontal]:after:h-[3px]',
        'hover:after:bg-ring data-[separator=active]:after:bg-ring focus-visible:after:bg-ring',
        className,
      )}
    />
  )
}


/**
 * 화면 한 장의 틀: 제목 줄(고정 높이 `screen-head`) / 본문. 화면은 이 부품으로만 틀을 잡는다. 떠 있는 입력은 셸이 `FloatDock` 으로 한 번만 그린다.
 * 제목 줄 자리: 제목 · 한 줄 설명 · `lead`(탭 · 거르기 · 경로처럼 화면마다 다른 것) · `actions`(그 화면의 단추) · `common`(모든 화면 공통 단추).
 * 제목은 줄이지 않는다. 넘치면 설명 → 그 화면 단추의 글자(`group-data-[tight]/head:hidden`) → `lead`(그 안에서 접거나 옆으로 넘긴다) 순으로 줄이고 높이는 바꾸지 않는다. 설명은 줄이 944px 보다 좁으면 감춘다.
 */
export function ScreenFrame({
  title,
  hideTitle,
  description,
  lead,
  actions,
  common,
  children,
  className,
  ...p
}: Omit<React.ComponentProps<'div'>, 'title'> & {
  title: React.ReactNode
  /** 제목을 화면에 그리지 않는다 (읽어 주는 이름으로만 둔다) */
  hideTitle?: boolean
  description?: React.ReactNode
  lead?: React.ReactNode
  actions?: React.ReactNode
  common?: React.ReactNode
}) {
  const head = React.useRef<HTMLElement>(null)
  // `lead` 가 들어갈 자리가 모자라면 머리 줄에 `data-tight` 를 단다
  React.useLayoutEffect(() => {
    const el = head.current
    const box = el?.querySelector('[data-screen-lead]')
    if (!el || !box) return
    const fit = () => {
      delete el.dataset.tight
      if (box.scrollWidth > box.clientWidth) el.dataset.tight = ''
    }
    fit()
    const ro = new ResizeObserver(fit)
    for (const x of [el, box, ...box.children, ...el.querySelectorAll('[data-screen-actions]')]) ro.observe(x)
    return () => {
      ro.disconnect()
      delete el.dataset.tight
    }
  }, [!lead])
  return (
    <div data-screen-frame className={cn('flex h-full min-h-0 flex-1 flex-col', className)} {...p}>
      <header ref={head} data-screen-head className="group/head @container/head flex h-screen-head shrink-0 items-center gap-3 border-b border-line px-screen-x">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          <h1 className={hideTitle ? 'sr-only' : 'max-w-full shrink-0 truncate text-title font-semibold tracking-tight text-ink'}>{title}</h1>
          {description ? <p className="hidden min-w-0 shrink-[100000] truncate text-meta text-ink2 @5xl/head:block group-data-[tight]/head:hidden">{description}</p> : null}
          {lead ? <div data-screen-lead className="flex min-w-0 flex-auto items-center gap-1.5 no-scrollbar overflow-x-auto overflow-y-hidden">{lead}</div> : null}
        </div>
        {actions || common ? (
          <div data-screen-actions className="flex shrink-0 items-center gap-1.5">
            {actions}
            {common}
          </div>
        ) : null}
      </header>
      <div data-screen-body className="relative flex min-h-0 flex-1 flex-col">
        {children}
      </div>
    </div>
  )
}

/** 칸 머리: 화면 본문을 나눈 칸(Run 목록 · 대화 · 미리 보기)의 맨 위 한 줄. 높이는 `pane-head` 하나 */
export function PaneHead({
  title,
  count,
  leading,
  actions,
  className,
  ...p
}: Omit<React.ComponentProps<'div'>, 'title' | 'children'> & {
  title?: React.ReactNode
  count?: number
  /** 제목 앞의 것, 또는 제목 대신 놓는 것 (돌아가기 · 탭 · 경로) */
  leading?: React.ReactNode
  actions?: React.ReactNode
}) {
  return (
    <div data-pane-head className={cn('flex h-pane-head shrink-0 items-center gap-2 border-b border-line bg-bg px-4', className)} {...p}>
      <div className="flex min-w-0 flex-1 items-center gap-2">
        {leading}
        {title ? <h2 className="min-w-0 truncate text-sub font-semibold text-ink">{title}</h2> : null}
        {count !== undefined ? <span className="shrink-0 text-meta text-ink2 tabular-nums">{count}</span> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-1.5">{actions}</div> : null}
    </div>
  )
}

/**
 * 떠 있는 입력의 자리: 화면 본문 아래쪽 가운데. 자리를 차지하지 않고 본문이 그 뒤로 스크롤된다 (본문은 `pb-float-clear` 로 비운다).
 * 화면 자리(제목 줄 + 본문)를 감싼 `relative` 칸 안에 셸이 한 번만 놓는다. 아래 기준 자리는 그대로이고 위로만 커진다.
 */
export function FloatDock({ children, className, ...p }: React.ComponentProps<'div'>) {
  return (
    <div data-float-dock className={cn('pointer-events-none absolute inset-x-0 bottom-float-gap z-10 flex justify-center px-screen-x', className)} {...p}>
      <div className="pointer-events-auto w-full max-w-float">{children}</div>
    </div>
  )
}

/** `onToggle` 을 주면 머리를 눌러 접고 편다. `open` 이 거짓이면 본문을 그리지 않는다 */
export function Section({
  title,
  count,
  actions,
  open = true,
  onToggle,
  children,
  className,
  bodyClassName,
}: {
  title: React.ReactNode
  count?: number
  actions?: React.ReactNode
  open?: boolean
  onToggle?: () => void
  children: React.ReactNode
  className?: string
  bodyClassName?: string
}) {
  const head = (
    <>
      <h2 className="text-sub font-semibold text-ink">{title}</h2>
      {count !== undefined ? <span className="text-meta text-ink2 tabular-nums">{count}</span> : null}
    </>
  )
  return (
    <section className={cn('flex min-w-0 flex-col', className)} data-open={onToggle ? open : undefined}>
      <div className="flex h-8 items-center gap-2">
        {onToggle ? (
          <button
            type="button"
            aria-expanded={open}
            onClick={onToggle}
            className="-ml-1 flex min-w-0 flex-1 cursor-default items-center gap-2 self-stretch rounded-md pl-1 text-left hover:bg-hover focus-visible:-outline-offset-2 [&>svg]:size-3.5 [&>svg]:shrink-0 [&>svg]:text-ink2"
          >
            {open ? <ChevronDown /> : <ChevronRight />}
            {head}
          </button>
        ) : (
          <>
            {head}
            <div className="flex-1" />
          </>
        )}
        {actions}
      </div>
      {open ? <div className={cn('min-w-0', bodyClassName)}>{children}</div> : null}
    </section>
  )
}


/** 사이드바를 아이콘 줄로 접었다: 항목은 기호만, 이름은 툴팁으로 */
export const SidebarRail = React.createContext(false)

export function SidebarSection({ title, children }: { title?: React.ReactNode; children: React.ReactNode }) {
  const rail = React.useContext(SidebarRail)
  return (
    <div className={cn('flex flex-col gap-px', rail ? 'py-px' : 'py-1.5')}>
      {title && !rail ? <div className="px-2.5 pt-1 pb-1 text-meta font-medium text-ink2">{title}</div> : null}
      {children}
    </div>
  )
}

export function SidebarItem({
  icon,
  active,
  count,
  shortcut,
  tone,
  quiet,
  busy,
  children,
  className,
  ...p
}: React.ComponentProps<'button'> & {
  icon?: React.ReactNode
  active?: boolean
  count?: number
  shortcut?: string
  tone?: Tone
  /** 수가 내가 손댈 것이 아니다 (기다리면 되는 것뿐): 옅게 적는다 */
  quiet?: boolean
  /** 지금 돌고 있는 것이 있다: 도는 표시를 두고 이 글을 이름표로 쓴다. 접으면 점이 깜빡인다 */
  busy?: string
}) {
  const rail = React.useContext(SidebarRail)
  if (rail)
    return (
      <Tooltip content={children} side="right">
        <button
          type="button"
          aria-current={active ? 'page' : undefined}
          className={cn(
            'relative flex size-8 cursor-default items-center justify-center self-center rounded-md transition-colors no-drag [&_svg]:size-4',
            active ? 'bg-selected text-ink' : 'text-ink2 hover:bg-hover hover:text-ink',
            className,
          )}
          {...p}
        >
          {icon}
          <span className="sr-only">{children}</span>
          {count || tone || busy ? <Dot tone={tone ?? (quiet ? 'idle' : 'accent')} pulse={!!busy} className="absolute top-1 right-1" /> : null}
        </button>
      </Tooltip>
    )
  return (
    <button
      type="button"
      aria-current={active ? 'page' : undefined}
      className={cn(
        'group flex h-8 w-full cursor-default items-center gap-2.5 rounded-md px-2.5 text-left text-sub transition-colors no-drag',
        '[&_svg]:size-4 [&_svg]:shrink-0',
        active ? 'bg-selected font-medium text-ink [&_svg]:text-ink' : 'text-ink2 hover:bg-hover hover:text-ink',
        className,
      )}
      {...p}
    >
      {icon}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {tone ? <Dot tone={tone} /> : null}
      {busy ? <Spinner className="size-3 border-input border-t-warn motion-reduce:animate-none" label={busy} /> : null}
      {count ? (
        <span
          data-count={quiet ? 'quiet' : 'mine'}
          className={cn(
            'inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-full px-1 text-meta tabular-nums',
            quiet ? 'border border-line text-ink2' : 'bg-accent-soft text-ink',
          )}
        >
          {count > 99 ? '99+' : count}
        </span>
      ) : null}
      {shortcut ? (
        <span aria-hidden className="hidden font-mono text-min text-ink2 group-hover:inline">
          {shortcut}
        </span>
      ) : null}
    </button>
  )
}


export function Banner({
  tone = 'info',
  title,
  children,
  actions,
  onDismiss,
  dismissLabel,
  className,
}: {
  tone?: 'info' | 'warn' | 'danger' | 'accent'
  title?: React.ReactNode
  children?: React.ReactNode
  actions?: React.ReactNode
  className?: string
} & ({ onDismiss?: undefined; dismissLabel?: undefined } | { onDismiss: () => void; dismissLabel: string })) {
  const icon = tone === 'info' ? <Info /> : <AlertTriangle />
  return (
    <div
      role={tone === 'danger' ? 'alert' : 'status'}
      data-error-box={tone === 'danger' ? '' : undefined}
      className={cn(
        'flex items-start gap-2.5 rounded-lg border px-3 py-2.5 text-sub',
        tone === 'info' && 'border-line bg-panel',
        tone === 'warn' && 'border-warn bg-panel',
        tone === 'danger' && 'border-danger bg-panel',
        tone === 'accent' && 'border-accent bg-panel',
        className,
      )}
    >
      <span
        aria-hidden
        className={cn(
          'mt-0.5 shrink-0 [&_svg]:size-4',
          tone === 'info' && 'text-ink2',
          tone === 'warn' && 'text-warn',
          tone === 'danger' && 'text-danger',
          tone === 'accent' && 'text-accent',
        )}
      >
        {icon}
      </span>
      <div className="min-w-0 flex-1">
        {title ? (
          <div data-error-text className="font-medium text-ink">
            {title}
          </div>
        ) : null}
        {children ? (
          <div data-error-text className={cn('text-ink2', title && 'mt-0.5')}>
            {children}
          </div>
        ) : null}
        {tone === 'danger' ? <ErrorHelpLink className="mt-1" /> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-1.5">{actions}</div> : null}
      {onDismiss ? (
        <button
          type="button"
          aria-label={dismissLabel}
          onClick={onDismiss}
          className="-mr-1 inline-flex size-6 shrink-0 cursor-default items-center justify-center rounded-md text-ink2 hover:bg-hover hover:text-ink"
        >
          <X className="size-3.5" />
        </button>
      ) : null}
    </div>
  )
}

/** 창 맨 위 경고 띠 (doctor 실패 · 서버 복구 중) */
export function TopStrip({ tone, children, actions }: { tone: 'warn' | 'danger'; children: React.ReactNode; actions?: React.ReactNode }) {
  return (
    <div
      role="status"
      className={cn(
        'flex h-8 shrink-0 items-center gap-2 border-b px-4 text-meta text-ink',
        tone === 'warn' ? 'border-warn bg-warn-soft' : 'border-danger bg-danger-soft',
      )}
    >
      <Dot tone={tone} />
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {actions}
    </div>
  )
}


export function ErrorLine({
  children,
  onRetry,
  retryLabel,
  className,
}: {
  children: React.ReactNode
  className?: string
} & ({ onRetry?: undefined; retryLabel?: undefined } | { onRetry: () => void; retryLabel: string })) {
  return (
    <div role="alert" data-error-box className={cn('flex items-center gap-2 text-sub text-ink2', className)}>
      <Dot tone="danger" />
      <span className="min-w-0 flex-1">
        <span data-error-text>{children}</span> <ErrorHelpLink />
      </span>
      {onRetry ? (
        <button
          type="button"
          onClick={onRetry}
          className="shrink-0 cursor-default text-meta font-medium text-ink underline decoration-accent underline-offset-4"
        >
          {retryLabel}
        </button>
      ) : null}
    </div>
  )
}


export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
  compact,
}: {
  icon?: React.ReactNode
  title: React.ReactNode
  description?: React.ReactNode
  action?: React.ReactNode
  className?: string
  compact?: boolean
}) {
  return (
    <div className={cn('flex flex-col items-center justify-center text-center', compact ? 'gap-1 py-6' : 'gap-2 py-14', className)}>
      {icon ? (
        <div aria-hidden className={cn('mb-1 [&_svg]:size-6 [&_svg]:stroke-ink3', compact && '[&_svg]:size-5')}>
          {icon}
        </div>
      ) : null}
      <div className={cn('font-medium text-ink', compact ? 'text-sub' : 'text-body')}>{title}</div>
      {description ? <div className="max-w-[360px] text-sub text-ink2">{description}</div> : null}
      {action ? <div className="mt-2">{action}</div> : null}
    </div>
  )
}


export function Skeleton({ className }: { className?: string }) {
  return <div aria-hidden className={cn('animate-pulse rounded-md bg-muted', className)} />
}

/** 목록 자리표 */
export function SkeletonList({ rows = 4, className }: { rows?: number; className?: string }) {
  return (
    <div role="status" aria-label="Loading" className={cn('flex flex-col gap-2', className)}>
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton key={i} className={cn('h-9', i % 3 === 2 ? 'w-2/3' : 'w-full')} />
      ))}
    </div>
  )
}


export function Stat({
  label,
  value,
  tone,
  onClick,
  className,
}: {
  label: React.ReactNode
  value: React.ReactNode
  tone?: Tone
  onClick?: () => void
  className?: string
}) {
  const Comp = onClick ? 'button' : 'div'
  return (
    <Comp
      type={onClick ? 'button' : undefined}
      onClick={onClick}
      className={cn(
        'flex min-w-[120px] cursor-default flex-col items-start gap-0.5 rounded-lg border border-line bg-panel px-3.5 py-2.5 text-left',
        onClick && 'transition-colors hover:border-ring',
        className,
      )}
    >
      <span className="flex items-center gap-1.5 text-meta text-ink2">
        {tone ? <Dot tone={tone} /> : null}
        {label}
      </span>
      <span className="text-title font-semibold text-ink tabular-nums">{value}</span>
    </Comp>
  )
}


export function KeyValue({ rows, className }: { rows: { k: React.ReactNode; v: React.ReactNode }[]; className?: string }) {
  return (
    <dl className={cn('grid grid-cols-[minmax(88px,auto)_1fr] gap-x-4 gap-y-1.5 text-sub', className)}>
      {rows.map((r, i) => (
        <React.Fragment key={i}>
          <dt className="text-ink2">{r.k}</dt>
          <dd className="min-w-0 break-words text-ink">{r.v}</dd>
        </React.Fragment>
      ))}
    </dl>
  )
}


export function Progress({
  value,
  label,
  detail,
  steady,
  className,
}: {
  /** 0~100 */
  value: number
  label?: React.ReactNode
  detail?: React.ReactNode
  /** 한도가 아니라 끝을 향해 가는 진행률: 높아져도 경고 색으로 바꾸지 않는다 */
  steady?: boolean
  className?: string
}) {
  const v = Math.max(0, Math.min(100, value))
  const tone = steady ? 'bg-ink2' : v >= 90 ? 'bg-danger' : v >= 70 ? 'bg-warn' : 'bg-ink2'
  return (
    <div className={cn('flex flex-col gap-1', className)}>
      {label || detail ? (
        <div className="flex items-center justify-between gap-2 text-meta">
          <span className="text-ink2">{label}</span>
          <span className="text-ink2 tabular-nums">{detail ?? `${Math.round(v)}%`}</span>
        </div>
      ) : null}
      <div role="progressbar" aria-valuenow={Math.round(v)} aria-valuemin={0} aria-valuemax={100} className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div className={cn('h-full rounded-full transition-[width]', tone)} style={{ width: `${v}%` }} />
      </div>
    </div>
  )
}


export function ListRow({
  size = 'md',
  leading,
  title,
  subtitle,
  meta,
  actions,
  selected,
  interactive = true,
  className,
  onKeyDown,
  ...p
}: Omit<React.ComponentProps<'div'>, 'title'> & {
  size?: 'md' | 'sm'
  leading?: React.ReactNode
  title: React.ReactNode
  subtitle?: React.ReactNode
  meta?: React.ReactNode
  actions?: React.ReactNode
  selected?: boolean
  interactive?: boolean
}) {
  const pressable = interactive && !!p.onClick
  return (
    <div
      role={pressable ? 'button' : undefined}
      tabIndex={pressable ? 0 : undefined}
      onKeyDown={(e) => {
        if (pressable && (e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
          e.preventDefault()
          e.currentTarget.click()
        }
        onKeyDown?.(e)
      }}
      className={cn(
        'group flex cursor-default items-center gap-3 rounded-md focus-visible:-outline-offset-2',
        size === 'sm' ? 'min-h-9 px-2 py-1.5' : 'min-h-10 px-3 py-2',
        interactive && 'hover:bg-hover',
        selected && 'bg-selected',
        className,
      )}
      {...p}
    >
      {leading ? <div className="flex shrink-0 items-center">{leading}</div> : null}
      <div className="min-w-0 flex-1">
        <div className="truncate text-sub text-ink">{title}</div>
        {subtitle ? <div className="mt-0.5 truncate text-meta text-ink2">{subtitle}</div> : null}
      </div>
      {meta ? <div className="flex shrink-0 items-center gap-2 text-meta text-ink2">{meta}</div> : null}
      {actions ? (
        <div className="flex shrink-0 items-center gap-0.5" onClick={(e) => e.stopPropagation()}>
          {actions}
        </div>
      ) : null}
    </div>
  )
}
