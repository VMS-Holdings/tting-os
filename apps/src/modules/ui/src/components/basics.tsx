// 작은 기본 부품: 카드 · 배지 · 상태 점 · 거르개 칩 · 단축키 · 이니셜 · 구분선 · 도는 표시.
import { cva, type VariantProps } from 'class-variance-authority'
import * as React from 'react'
import { cn } from '../lib/cn'


export function Card({ className, interactive, ...props }: React.ComponentProps<'div'> & { interactive?: boolean }) {
  return (
    <div
      className={cn('rounded-lg border border-line bg-panel text-ink', interactive && 'cursor-default transition-colors hover:border-ring', className)}
      {...props}
    />
  )
}

export function CardHeader({
  title,
  description,
  actions,
  className,
}: {
  title: React.ReactNode
  description?: React.ReactNode
  actions?: React.ReactNode
  className?: string
}) {
  return (
    <div className={cn('flex items-start gap-3 px-4 pt-3 pb-2', className)}>
      <div className="min-w-0 flex-1">
        <div className="text-body font-semibold">{title}</div>
        {description ? <div className="mt-0.5 text-sub text-ink2">{description}</div> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-1">{actions}</div> : null}
    </div>
  )
}

export function CardBody({ className, ...p }: React.ComponentProps<'div'>) {
  return <div className={cn('px-4 pb-4', className)} {...p} />
}


const badgeVariants = cva('inline-flex items-center gap-1 rounded-sm font-medium whitespace-nowrap', {
  variants: {
    tone: {
      neutral: 'bg-muted text-ink2',
      accent: 'bg-accent-soft text-ink',
      outline: 'border border-line text-ink2',
      warn: 'bg-warn-soft text-ink',
      danger: 'bg-danger-soft text-ink',
    },
    size: {
      sm: 'h-5 px-1.5 text-min',
      md: 'h-6 px-2 text-meta',
    },
  },
  defaultVariants: { tone: 'neutral', size: 'sm' },
})

export interface BadgeProps extends React.ComponentProps<'span'>, VariantProps<typeof badgeVariants> {}

export function Badge({ className, tone, size, ...p }: BadgeProps) {
  return <span className={cn(badgeVariants({ tone, size }), className)} {...p} />
}

/** 숫자 배지 (사이드바 · 칸 머리) */
export function CountBadge({ n, tone = 'neutral' }: { n: number; tone?: 'neutral' | 'accent' }) {
  if (n <= 0) return null
  return (
    <span
      className={cn(
        'inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-full px-1 font-mono text-min',
        tone === 'accent' ? 'bg-accent-soft text-ink' : 'bg-muted text-ink2',
      )}
    >
      {n > 99 ? '99+' : n}
    </span>
  )
}


/** 할 일 · Run · 대화에서: `warn` 진행 중(경고도), `accent` 내 답을 기다림, `done` 끝남, `danger` 실패 · 기한 지남. `ok` 는 검토 중 · 연결됨 */
export type Tone = 'ok' | 'warn' | 'danger' | 'accent' | 'done' | 'idle' | 'ink'

const dotTone: Record<Tone, string> = {
  ok: 'bg-ok',
  warn: 'bg-warn',
  danger: 'bg-danger',
  accent: 'bg-accent',
  done: 'bg-task-done',
  idle: 'bg-ink3',
  ink: 'bg-ink2',
}

/** 색만으로 뜻을 전하지 않도록, 뜻이 있는 점에는 label 을 준다 (화면 읽기 · 마우스 올림) */
export function Dot({ tone = 'idle', pulse, label, className }: { tone?: Tone; pulse?: boolean; label?: string; className?: string }) {
  return (
    <span
      aria-hidden={label ? undefined : true}
      role={label ? 'img' : undefined}
      aria-label={label}
      title={label}
      className={cn('relative inline-flex size-2 shrink-0', className)}
    >
      {pulse ? <span className={cn('absolute inset-0 animate-ping rounded-full opacity-60 motion-reduce:animate-none', dotTone[tone])} /> : null}
      <span className={cn('relative inline-flex size-2 rounded-full', dotTone[tone])} />
    </span>
  )
}

export function Status({
  tone,
  label,
  pulse,
  className,
}: {
  tone: Tone
  label: React.ReactNode
  pulse?: boolean
  className?: string
}) {
  return (
    <span className={cn('inline-flex items-center gap-1.5 text-meta text-ink2', className)}>
      <Dot tone={tone} pulse={pulse} />
      {label}
    </span>
  )
}


export function FilterChip({
  active,
  count,
  children,
  className,
  ...p
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean; count?: number }) {
  return (
    <button
      type="button"
      aria-pressed={!!active}
      className={cn(
        'tap-target inline-flex h-7 items-center gap-1.5 rounded-sm border px-2.5 text-meta font-medium transition-colors cursor-default',
        active ? 'border-ink bg-selected text-ink' : 'border-line text-ink2 hover:bg-hover hover:text-ink',
        className,
      )}
      {...p}
    >
      {children}
      {count !== undefined ? <span className="text-meta tabular-nums text-ink2">{count}</span> : null}
    </button>
  )
}


export function Kbd({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <kbd
      aria-hidden
      className={cn(
        'inline-flex h-5 min-w-5 items-center justify-center rounded-sm border border-line bg-panel px-1 font-mono text-min text-ink2',
        className,
      )}
    >
      {children}
    </kbd>
  )
}


export function Avatar({ name, size = 'md', className }: { name: string; size?: 'sm' | 'md'; className?: string }) {
  const initial = name.trim().slice(0, 1).toUpperCase() || '?'
  return (
    <span
      aria-hidden
      className={cn(
        'inline-flex shrink-0 items-center justify-center rounded-full bg-muted font-semibold text-ink2',
        size === 'sm' ? 'size-5 text-min' : 'size-7 text-meta',
        className,
      )}
    >
      {initial}
    </span>
  )
}


export function Separator({ vertical, className }: { vertical?: boolean; className?: string }) {
  return (
    <div
      role="separator"
      aria-orientation={vertical ? 'vertical' : 'horizontal'}
      className={cn('shrink-0 bg-line', vertical ? 'h-full w-px' : 'h-px w-full', className)}
    />
  )
}


export function Spinner({ className, label }: { className?: string; label: string }) {
  return (
    <span
      role="status"
      aria-label={label}
      className={cn('inline-block size-4 animate-spin rounded-full border-2 border-line border-t-ink2', className)}
    />
  )
}
