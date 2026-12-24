// 탐색기 부품: 개념 종류 점 · 관계 선 견본 · 겹쳐 뜨는 HUD · 오른쪽 검사 칸 · 요일 고르기.
import { X } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'
import type { GraphEdgeKind, GraphKind } from '../lib/tokens'
import { Dot, type Tone } from './basics'

/** 팔레트에 제 색이 없는 종류가 빌려 쓰는 색 */
const KIND_ALIAS: Record<string, GraphKind> = {
  policy: 'spec',
  rule: 'spec',
  decision: 'analysis',
  fact: 'system',
  promise: 'issue',
  preference: 'person',
  proposal: 'analysis',
  goal: 'analysis',
  request: 'issue',
  feature: 'analysis',
  external_service: 'other',
  project: 'issue',
  dataset: 'system',
  guide: 'spec',
  glossary: 'spec',
}

/** 개념 종류 → Graph 팔레트 토큰 */
export const graphKindOf = (type: string): GraphKind =>
  KIND_ALIAS[type] ?? ((['analysis', 'issue', 'system', 'spec', 'person'] as const).includes(type as never) ? (type as GraphKind) : 'other')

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

/** 이름표가 붙은 상자 (지식의 「지금」) */
export function LabeledBox({ label, children, className, ...p }: React.ComponentProps<'div'> & { label: React.ReactNode }) {
  return (
    <div className={cn('flex flex-col gap-1 rounded-lg border border-line bg-bg px-3 py-2.5', className)} {...p}>
      <span className="text-min font-semibold text-ink2">{label}</span>
      {children}
    </div>
  )
}

export interface TimelineItem {
  key: string
  time: React.ReactNode
  title: React.ReactNode
  detail?: React.ReactNode
}

/** 날짜 · 점 · 한 줄씩 이어지는 시간줄. 맨 위가 가장 새 것이다 */
export function Timeline({ items, className, ...p }: React.ComponentProps<'ol'> & { items: TimelineItem[] }) {
  return (
    <ol className={cn('flex flex-col px-3 pt-0.5', className)} {...p}>
      {items.map((it, i) => (
        <li key={it.key} className="grid grid-cols-[44px_1fr] gap-x-3.5 pb-3 last:pb-1">
          <span className="text-meta text-ink2 tabular-nums">{it.time}</span>
          <div className="relative flex min-w-0 flex-col gap-px">
            <span aria-hidden className={cn('absolute top-1.5 -left-[9px] size-[5px] rounded-full', i === 0 ? 'bg-accent' : 'bg-ink2')} />
            {i < items.length - 1 ? <span aria-hidden className="absolute top-[15px] -bottom-3.5 -left-[7px] w-px bg-line" /> : null}
            <span className="text-sub font-medium text-ink">{it.title}</span>
            {it.detail ? <span className="truncate text-meta text-ink2">{it.detail}</span> : null}
          </div>
        </li>
      ))}
    </ol>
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
