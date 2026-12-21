// 스킬 화면이 같이 쓰는 작은 부품: 에이전트 · 출처 · 만듦새 배지, 값 한 쌍, 숫자 칸, 30일 막대, 토큰 내역, 목록 틀.
import { Badge, Banner, Button, Dot, ScrollArea, Tooltip, cn, type Tone } from '@tting-task-manager/ui'
import { ArrowLeft, ChevronDown, ChevronRight } from 'lucide-react'
import type * as React from 'react'
import type { AgentProvider, HubDay, HubSkill, HubTokens } from '../../api-types'
import { getLang, useT } from '../../i18n'
import { AGENT_NAMES } from '../../parts/agents'
import { CLI_SETUP, go } from '../../shell/nav'
import { dayLabel, formatCount, formatTokens, splitCode } from './format'
import { asksToRecord, barLevel, chartSummary, type HubTab, hubRoute, type PlaceLabel, type ScoreTone, scoreTone, type Use, usageState } from './model'

/** 탭의 본문 폭 */
export const FRAME = 'mx-auto flex w-full max-w-page-full flex-col px-screen-x'
export const DASH = '—'
export const day = (iso: string): string => dayLabel(iso, getLang())
export const count = (n: number): string => formatCount(n, getLang())

/** 출처 · 설정한 곳. 옆의 경로가 먼저 줄어들고, 이름표는 아주 길 때만 줄인다 */
export function PlaceBadge({ label }: { label: PlaceLabel }) {
  const t = useT()
  const text = t(label.key, { name: label.name })
  return (
    <Badge tone="neutral" className="shrink-0" title={text}>
      <span data-place className="max-w-64 truncate">{text}</span>
    </Badge>
  )
}

export function codeText(text: string): React.ReactNode {
  return splitCode(text).map((part, i) =>
    i % 2 ? (
      <code key={i} className="font-mono text-meta">
        {part}
      </code>
    ) : (
      part
    ),
  )
}

export function SavedBadge({ saved }: { saved: HubSkill['saved'] }) {
  const t = useT()
  if (!saved) return null
  return <Badge tone={saved === 'same' ? 'outline' : 'warn'}>{t(saved === 'same' ? 'skillhub.saved_same' : 'skillhub.saved_differs')}</Badge>
}

const SCORE_BADGE: Record<ScoreTone, 'outline' | 'warn' | 'danger'> = { good: 'outline', warn: 'warn', bad: 'danger' }
const SCORE_DOT: Record<ScoreTone, Tone> = { good: 'ok', warn: 'warn', bad: 'danger' }

export function ScorePill({ score, size }: { score: number | null; size?: 'sm' | 'md' }) {
  const t = useT()
  if (score === null)
    return (
      <span role="img" aria-label={t('skillhub.score_none')} className="text-meta text-ink2">
        {DASH}
      </span>
    )
  const tone = scoreTone(score)
  return (
    <Badge role="img" tone={SCORE_BADGE[tone]} size={size} data-score={tone} aria-label={t('skillhub.score_label', { score, grade: t(`skillhub.grade_${tone}`) })} className="tabular-nums text-ink">
      <Dot tone={SCORE_DOT[tone]} />
      {score}
    </Badge>
  )
}

export function Pair({ label, children }: { label: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-2 text-meta">
      <span className="min-w-0 truncate text-ink2">{label}</span>
      <span className="shrink-0 text-ink tabular-nums">{children}</span>
    </div>
  )
}

/** 목록 줄의 사용 빈도 칸: 쓴 적 없음 · 30일 동안 안 씀 · 쓰는 중. `reads` 가 거짓이면 그 에이전트의 기록이 없다 */
export function UsageCell({ use, reads, agents }: { use: Use; reads: boolean; agents: AgentProvider[] }) {
  const t = useT()
  const state = usageState(use, reads)
  if (state === 'unread') return <p className="text-meta text-ink2">{t(asksToRecord(agents) ? 'skillhub.setup_not_recording' : 'skillhub.usage_unread')}</p>
  if (state === 'never') return <Badge data-use={state}>{t('skillhub.never_used')}</Badge>
  return (
    <div data-use={state} className="flex flex-col gap-0.5">
      {state === 'stale' ? <p className="text-meta text-ink2">{t('skillhub.stale_30d')}</p> : <Pair label={t('skillhub.last_30d')}>{t('skillhub.calls', { n: use.calls_30d })}</Pair>}
      <Pair label={t('skillhub.last_short')}>{use.last_used ? day(use.last_used) : DASH}</Pair>
    </div>
  )
}

/** 상세에서 사용 기록이 없는 까닭. 켜면 남는 에이전트는 켜는 곳을 연다 */
export function UnreadBanner({ agent }: { agent: AgentProvider }) {
  const t = useT()
  const provider = AGENT_NAMES[agent]
  if (!asksToRecord([agent])) return <Banner tone="info">{t('skillhub.usage_unread_hint', { provider })}</Banner>
  return (
    <Banner
      tone="info"
      actions={
        <Button size="sm" onClick={() => go(CLI_SETUP)}>
          {t('skillhub.setup_open')}
        </Button>
      }
    >
      {t('skillhub.usage_off_hint', { provider })}
    </Banner>
  )
}

/** 쓴 토큰. 기록에 스킬 · 서버 몫의 토큰이 없는 에이전트는 0 이 아니라 — */
export const spentText = (tokens: number | null): string => (tokens === null ? DASH : formatTokens(tokens))

export function StatTile({ label, value, sub }: { label: React.ReactNode; value: React.ReactNode; sub?: React.ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5 rounded-lg border border-line bg-panel px-3.5 py-2.5">
      <span className="text-meta text-ink2">{label}</span>
      <span className="text-title font-semibold text-ink tabular-nums">{value}</span>
      {sub ? <span className="text-meta text-ink2">{sub}</span> : null}
    </div>
  )
}

export function StatTiles({ children }: { children: React.ReactNode }) {
  return <div className="grid grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-2">{children}</div>
}

const BAR_HEIGHTS = ['h-px', 'h-1/12', 'h-2/12', 'h-3/12', 'h-4/12', 'h-5/12', 'h-6/12', 'h-7/12', 'h-8/12', 'h-9/12', 'h-10/12', 'h-11/12', 'h-full'] as const

export function DayBars({ days, tokens }: { days: HubDay[]; tokens: boolean }) {
  const t = useT()
  const { total, peak } = chartSummary(days)
  const first = days[0]
  const last = days.at(-1)
  if (!peak || !first || !last) return <p className="text-sub text-ink2">{t('skillhub.chart_empty')}</p>
  const calls = (n: number) => t('skillhub.calls', { n })
  const tip = (d: HubDay) =>
    tokens && d.tokens > 0 ? t('skillhub.chart_tip_tokens', { day: day(d.day), calls: calls(d.calls), tokens: formatTokens(d.tokens) }) : t('skillhub.chart_tip', { day: day(d.day), calls: calls(d.calls) })
  return (
    <figure className="flex flex-col gap-2 rounded-lg border border-line bg-panel px-3.5 py-3">
      <figcaption className="flex items-baseline justify-between gap-3 text-meta text-ink2">
        <span className="text-ink">{calls(total)}</span>
        <span>{t('skillhub.chart_peak', { day: day(peak.day), calls: calls(peak.calls) })}</span>
      </figcaption>
      <div role="img" data-testid="day-bars" aria-label={t('skillhub.chart_label', { total: calls(total), day: day(peak.day), max: calls(peak.calls) })} className="flex h-24 items-end gap-1">
        {days.map((d) => (
          <Tooltip key={d.day} content={tip(d)} side="top">
            <div data-day={d.day} className="group flex h-full min-w-0 flex-1 items-end">
              <div className={cn('w-full rounded-t-sm', d.calls ? 'bg-ink2 group-hover:bg-ink' : 'bg-line', BAR_HEIGHTS[barLevel(d.calls, peak.calls)])} />
            </div>
          </Tooltip>
        ))}
      </div>
      <div className="flex justify-between text-min text-ink2 tabular-nums">
        <span>{day(first.day)}</span>
        <span>{day(last.day)}</span>
      </div>
    </figure>
  )
}

const TOKEN_PARTS = ['input', 'output', 'cache_write', 'cache_read'] as const

export function TokenSplit({ tokens }: { tokens: HubTokens }) {
  const t = useT()
  return (
    <div className="flex flex-col gap-2">
      <dl className="grid grid-cols-4 divide-x divide-line rounded-lg border border-line bg-panel">
        {TOKEN_PARTS.map((part) => (
          <div key={part} data-tokens={part} className="flex min-w-0 flex-col gap-0.5 px-3.5 py-2.5">
            <dt className="text-meta text-ink2">{t(`skillhub.tokens_${part}`)}</dt>
            <dd className="text-heading font-semibold text-ink tabular-nums">{formatTokens(tokens[part])}</dd>
          </div>
        ))}
      </dl>
      <p className="text-meta text-ink2">{t('skillhub.tokens_note')}</p>
    </div>
  )
}

export function ColumnHead({ children }: { children: React.ReactNode }) {
  return <div className="flex items-center gap-4 px-3 text-meta text-ink2">{children}</div>
}

export function ListBox(p: React.ComponentProps<'div'>) {
  return <div className="divide-y divide-line rounded-lg border border-line bg-panel" {...p} />
}

/** 접을 수 있는 묶음의 머리. 오른쪽 끝에 수(`counts`)가 온다 */
export function GroupHead({ open, onToggle, counts, children }: { open: boolean; onToggle: () => void; counts: React.ReactNode; children: React.ReactNode }) {
  return (
    <button
      type="button"
      aria-expanded={open}
      onClick={onToggle}
      className="flex w-full min-w-0 cursor-default items-center gap-2 rounded-md px-1 py-1 text-left hover:bg-hover focus-visible:-outline-offset-2 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-ink2"
    >
      {open ? <ChevronDown /> : <ChevronRight />}
      {children}
      <span data-group-counts className="ml-auto shrink-0 pl-2 text-meta whitespace-nowrap text-ink2 tabular-nums">
        {counts}
      </span>
    </button>
  )
}

/** 누르면 상세가 열리는 줄. 줄 안의 스위치 · 단추는 `HubRowControls` 로 감싼다 */
export function HubRow({ dim, onOpen, className, children, ...p }: React.ComponentProps<'div'> & { dim?: boolean; onOpen: () => void }) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return
        e.preventDefault()
        onOpen()
      }}
      className={cn('flex cursor-default items-center gap-4 px-3 py-2 first:rounded-t-lg last:rounded-b-lg hover:bg-hover focus-visible:-outline-offset-2', dim && 'opacity-60', className)}
      {...p}
    >
      {children}
    </div>
  )
}

export function HubRowControls({ className, ...p }: React.ComponentProps<'div'>) {
  return <div className={className} onClick={(e) => e.stopPropagation()} {...p} />
}

export function MoreButton({ left, onMore }: { left: number; onMore: () => void }) {
  const t = useT()
  if (left <= 0) return null
  return (
    <div className="flex justify-center">
      <Button variant="ghost" size="sm" onClick={onMore} data-testid="skills-more">
        {t('skillhub.more', { left })}
      </Button>
    </div>
  )
}

export function DetailFrame({ tab, children }: { tab: HubTab; children: React.ReactNode }) {
  const t = useT()
  return (
    <ScrollArea className="flex-1">
      <div data-testid="skills-detail" className="mx-auto flex w-full max-w-page-full flex-col gap-6 px-screen-x py-6">
        <div>
          <Button variant="ghost" size="sm" onClick={() => go(hubRoute(tab))} data-testid="skills-back">
            <ArrowLeft />
            {t(`skillhub.tab_${tab}`)}
          </Button>
        </div>
        {children}
      </div>
    </ScrollArea>
  )
}
