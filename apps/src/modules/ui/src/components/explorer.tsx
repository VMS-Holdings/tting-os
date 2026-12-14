// 탐색기 부품: 개념 종류 점 · 관계 선 견본 · 겹쳐 뜨는 HUD · 오른쪽 검사 칸 · 요일 고르기.
import { X } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'
import type { GraphEdgeKind, GraphKind } from '../lib/tokens'
import { Dot, type Tone } from './basics'

/** 개념 종류 → Graph 팔레트 토큰 (policy 는 spec 색) */
export const graphKindOf = (type: string): GraphKind =>
  type === 'policy' ? 'spec' : (['analysis', 'issue', 'system', 'spec', 'person'] as const).includes(type as never) ? (type as GraphKind) : 'other'

export function KindDot({ type, className, size = 'md' }: { type: string; className?: string; size?: 'sm' | 'md' }) {
  return (
    <span
      aria-hidden
      className={cn('inline-block shrink-0 rounded-full', size === 'sm' ? 'size-1.5' : 'size-2', className)}
      style={{ background: `var(--graph-${graphKindOf(type)})` }}
    />
  )
}

/** 관계 종류 선 견본 (Graph 선 팔레트) */
export function EdgeLine({ kind, className }: { kind: GraphEdgeKind; className?: string }) {
  return <span aria-hidden className={cn('inline-block h-0.5 w-3 shrink-0 rounded-full', className)} style={{ background: `var(--graph-edge-${kind})` }} />
}

/** 캔버스 위에 떠 있는 띠 */
export function HudBar({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <div className={cn('pointer-events-auto flex items-center gap-3 rounded-lg border border-line bg-panel px-3 py-1.5 shadow-pop', className)}>
      {children}
    </div>
  )
}

export function HudMetric({ label, value, tone }: { label: React.ReactNode; value: React.ReactNode; tone?: Tone }) {
  return (
    <span className="inline-flex items-center gap-1.5 text-meta text-ink2">
      {tone ? <Dot tone={tone} /> : null}
      {label}
      <span className="text-ink tabular-nums">{value}</span>
    </span>
  )
}

/** 오른쪽에서 밀려 나오는 검사 칸 */
export function SidePanel({
  title,
  subtitle,
  leading,
  onClose,
  closeLabel,
  children,
  className,
}: {
  title: React.ReactNode
  subtitle?: React.ReactNode
  leading?: React.ReactNode
  children: React.ReactNode
  className?: string
} & ({ onClose?: undefined; closeLabel?: undefined } | { onClose: () => void; closeLabel: string })) {
  return (
    <aside className={cn('flex h-full min-h-0 w-inspector shrink-0 flex-col border-l border-line bg-panel', className)}>
      <div className="flex shrink-0 items-start gap-2 border-b border-line px-4 py-3">
        {leading ? <div className="pt-1.5">{leading}</div> : null}
        <div className="min-w-0 flex-1">
          <div className="text-body font-semibold text-ink">{title}</div>
          {subtitle ? <div className="mt-0.5 text-meta text-ink2">{subtitle}</div> : null}
        </div>
        {onClose ? (
          <button
            type="button"
            aria-label={closeLabel}
            onClick={onClose}
            className="-mr-1 inline-flex size-7 shrink-0 cursor-default items-center justify-center rounded-md text-ink2 hover:bg-hover hover:text-ink"
          >
            <X className="size-4" />
          </button>
        ) : null}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">{children}</div>
    </aside>
  )
}

/** 요일 고르기 (0=일 … 6=토) */
export function WeekdayPicker({
  value,
  onChange,
  labels,
  className,
  'aria-label': ariaLabel,
}: {
  value: number[]
  onChange?: (v: number[]) => void
  /** 일~토 7개 */
  labels: string[]
  className?: string
  'aria-label'?: string
}) {
  const order = [1, 2, 3, 4, 5, 6, 0]
  return (
    <div role="group" aria-label={ariaLabel} className={cn('inline-flex gap-1', className)}>
      {order.map((d) => {
        const on = value.includes(d)
        const Comp = onChange ? 'button' : 'span'
        return (
          <Comp
            key={d}
            type={onChange ? 'button' : undefined}
            aria-pressed={onChange ? on : undefined}
            onClick={onChange ? () => onChange(on ? value.filter((x) => x !== d) : [...value, d].sort()) : undefined}
            className={cn(
              'inline-flex size-6 cursor-default items-center justify-center rounded-sm border text-min font-medium transition-colors',
              on ? 'border-ink bg-selected text-ink' : 'border-line text-ink2',
              onChange && !on && 'hover:bg-hover hover:text-ink',
            )}
          >
            {labels[d]}
          </Comp>
        )
      })}
    </div>
  )
}
