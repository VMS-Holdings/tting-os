// AI 사용량: 제공자 표식 · 사용량 고리(한도 둘까지 안팎으로) · 한도 막대 · 문맥의 작은 막대와 구성 막대. 80% 부터 warn, 95% 부터 danger.
import * as React from 'react'
import { cn } from '../lib/cn'

export type UsageLevel = 'normal' | 'warn' | 'danger'

export const USAGE_WARN = 80
export const USAGE_DANGER = 95

export const usageLevel = (percent: number): UsageLevel => (percent >= USAGE_DANGER ? 'danger' : percent >= USAGE_WARN ? 'warn' : 'normal')

const clamp = (p: number) => Math.max(0, Math.min(100, Number.isFinite(p) ? p : 0))
const INK: Record<UsageLevel, string> = { normal: 'text-ink2', warn: 'text-warn', danger: 'text-danger' }
const FILL: Record<UsageLevel, string> = { normal: 'bg-ink2', warn: 'bg-warn', danger: 'bg-danger' }

const VIEW = 32
const CENTER = VIEW / 2
const STROKE = 2.4
/** 바깥(가장 많이 쓴 한도) · 안쪽(그다음) 고리 반지름 */
const RADII = [13.4, 9.6]
const RAYS = 8

const line = { fill: 'none', stroke: 'currentColor', strokeLinecap: 'round', strokeLinejoin: 'round' } as const

const MARKS: Record<string, React.ReactNode> = {
  claude: (
    <g className="text-accent" {...line} strokeWidth={1.7}>
      {Array.from({ length: RAYS }, (_, k) => {
        const a = (k * 2 * Math.PI) / RAYS
        return <line key={k} x1={CENTER + Math.cos(a) * 1.6} y1={CENTER + Math.sin(a) * 1.6} x2={CENTER + Math.cos(a) * 5} y2={CENTER + Math.sin(a) * 5} />
      })}
    </g>
  ),
  agy: <path className="text-task-done" {...line} strokeWidth={2.4} d="M11.6 20.2 16 11.4l4.4 8.8" />,
  codex: <path className="text-ink" {...line} strokeWidth={1.9} d="m11.8 12.6 3.6 3.4-3.6 3.4M16.8 19.6h3.6" />,
  gemini: <path className="text-ink" {...line} strokeWidth={1.7} d="M16 10.6c.6 3.4 2 4.8 5.4 5.4-3.4.6-4.8 2-5.4 5.4-.6-3.4-2-4.8-5.4-5.4 3.4-.6 4.8-2 5.4-5.4Z" />,
  cursor: <path className="text-ink" {...line} strokeWidth={1.7} d="m11.6 11.6 8.8 3.4-3.8 1.6-1.6 3.8Z" />,
  grok: <path className="text-ink" {...line} strokeWidth={1.9} d="m11.8 11.8 8.4 8.4M20.2 11.8l-3 3M14.8 17.2l-3 3" />,
}

/** 가운데에 놓는 제공자 표식 (32 좌표계). 모르는 제공자는 이름 첫 글자 */
function Mark({ provider, name }: { provider: string; name: string }) {
  const known = MARKS[provider]
  if (known) return known
  return (
    <text x={CENTER} y={CENTER} textAnchor="middle" dominantBaseline="central" fontSize={9} fontWeight={600} className="fill-ink">
      {(name.trim()[0] ?? '?').toUpperCase()}
    </text>
  )
}

export function ProviderMark({ provider, name, className }: { provider: string; name: string; className?: string }) {
  return (
    <svg viewBox="8 8 16 16" aria-hidden className={cn('size-4 shrink-0', className)} data-provider-mark={provider}>
      <Mark provider={provider} name={name} />
    </svg>
  )
}

export const ringLimits = (limits: number[]): number[] => [...limits].sort((a, b) => b - a).slice(0, RADII.length)

/** 제공자 하나의 사용량 고리. `limits` 는 한도별 % — 가장 많이 쓴 둘만 그린다(바깥이 가장 많이 쓴 것) */
export function UsageRing({ provider, name, limits, className }: { provider: string; name: string; limits: number[]; className?: string }) {
  return (
    <svg viewBox={`0 0 ${VIEW} ${VIEW}`} aria-hidden className={cn('size-[30px] shrink-0', className)} data-usage-ring={provider}>
      {ringLimits(limits).map((p, k) => {
        const r = RADII[k]!
        const around = 2 * Math.PI * r
        const level = usageLevel(p)
        return (
          <g key={k} fill="none" strokeWidth={STROKE}>
            <circle cx={CENTER} cy={CENTER} r={r} className="stroke-input" />
            <circle
              cx={CENTER}
              cy={CENTER}
              r={r}
              data-level={level}
              stroke="currentColor"
              strokeLinecap="round"
              strokeDasharray={`${(around * clamp(p)) / 100} ${around}`}
              transform={`rotate(-90 ${CENTER} ${CENTER})`}
              className={INK[level]}
            />
          </g>
        )
      })}
      <Mark provider={provider} name={name} />
    </svg>
  )
}

/** 한도 하나: 이름 · % · 덧붙임(초기화 시각) · 막대 */
export function UsageBar({ label, percent, detail, className }: { label: React.ReactNode; percent: number; detail?: React.ReactNode; className?: string }) {
  const p = clamp(percent)
  const level = usageLevel(p)
  return (
    <div className={cn('flex flex-col gap-1', className)}>
      <div className="flex items-baseline justify-between gap-3 text-sub">
        <span className="min-w-0 truncate text-ink">{label}</span>
        <span className="shrink-0 text-meta tabular-nums text-ink2">{Math.round(p)}%</span>
      </div>
      <div role="progressbar" aria-valuenow={Math.round(p)} aria-valuemin={0} aria-valuemax={100} data-level={level} className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div className={cn('h-full rounded-full transition-[width]', FILL[level])} style={{ width: `${p}%` }} />
      </div>
      {detail ? <span className="text-min tabular-nums text-ink2">{detail}</span> : null}
    </div>
  )
}

export function MiniMeter({ percent, className }: { percent: number; className?: string }) {
  const p = clamp(percent)
  const level = usageLevel(p)
  return (
    <span aria-hidden data-level={level} className={cn('inline-block h-[4px] w-[44px] shrink-0 overflow-hidden rounded-full bg-muted', className)}>
      <span className={cn('block h-full rounded-full', FILL[level])} style={{ width: `${Math.max(p, 2)}%` }} />
    </span>
  )
}

export type PartTone = 'messages' | 'mcp' | 'tools' | 'skills' | 'notes' | 'system' | 'memory' | 'agents' | 'other'

const PART: Record<PartTone, string> = {
  messages: 'bg-(--graph-analysis)',
  mcp: 'bg-accent',
  tools: 'bg-(--graph-issue)',
  skills: 'bg-(--graph-spec)',
  notes: 'bg-ink3',
  system: 'bg-(--graph-other)',
  memory: 'bg-(--graph-system)',
  agents: 'bg-(--graph-person)',
  other: 'bg-ink2',
}

/** 항목 이름 앞의 색 표시. `tone` 이 없으면 빈 칸(쓰지 않은 자리) */
export function PartSwatch({ tone, className }: { tone?: PartTone; className?: string }) {
  return <span aria-hidden className={cn('inline-block size-[8px] shrink-0 rounded-[2px]', tone ? PART[tone] : 'border border-ink3', className)} />
}

/** 한도 하나를 항목들이 나눠 쓴 막대. `percent` 는 한도에 대한 몫 */
export function PartsBar({ parts, className }: { parts: { id: string; percent: number; tone: PartTone }[]; className?: string }) {
  return (
    <div aria-hidden className={cn('flex h-[6px] gap-px overflow-hidden rounded-full bg-muted', className)}>
      {parts.map((p) => (
        <span key={p.id} data-part={p.id} className={cn('block h-full', PART[p.tone])} style={{ width: `${clamp(p.percent)}%` }} />
      ))}
    </div>
  )
}
