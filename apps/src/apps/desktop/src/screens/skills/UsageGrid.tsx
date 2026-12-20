// 날짜 × 시간 표와, 고른 때의 사용 기록. 「사용 기록」 탭과 스킬 · MCP 상세가 같이 쓴다.
import { Badge, ErrorLine, Section, SkeletonList, Tooltip, cn } from '@tting-task-manager/ui'
import * as React from 'react'
import type { HubEvent, HubEventFilter, HubUsageDay } from '../../api-types'
import { getLang, useT } from '../../i18n'
import { AgentLabel } from '../../parts/agent-mark'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { dayParts } from './format'
import { firstSlot, heatLevel, heatPeak, hubRoute, keptSlot, PAGE, serverKey, type Slot, slotCalls, slotId, stepSlot } from './model'
import { HubRow, ListBox, MoreButton } from './parts'

const DETAIL_DAYS = 7
/** 이보다 긴 기간은 칸을 낮게 그려 아래의 목록이 멀어지지 않게 한다 */
const TALL_ROWS = 7
const LABELED_HOURS = 3
const HOURS = Array.from({ length: 24 }, (_, h) => h)
const HEAT = ['bg-hover', 'bg-ink/25', 'bg-ink/45', 'bg-ink/70', 'bg-ink'] as const
const PICKED = 'relative z-10 ring-2 ring-ink ring-offset-2 ring-offset-panel'
const COLS = { day: 'w-20 shrink-0', total: 'w-16 shrink-0 text-right' }

interface GridProps {
  days: HubUsageDay[]
  slot: Slot | null
  onPick: (s: Slot) => void
}

export function UsageGrid({ days, slot, onPick }: GridProps) {
  const t = useT()
  const box = React.useRef<HTMLDivElement>(null)
  const latest = React.useRef(onPick)
  React.useLayoutEffect(() => {
    latest.current = onPick
  })
  // 줄이 바뀌지 않으면 다시 그리지 않게 늘 같은 함수를 준다 (30일이면 칸이 720개다)
  const pick = React.useCallback((s: Slot) => latest.current(s), [])
  const peak = heatPeak(days)
  const stop = slot ?? firstSlot(days)
  const tall = days.length <= TALL_ROWS
  const onKeyDown = (e: React.KeyboardEvent) => {
    const next = stop && !e.metaKey && !e.ctrlKey && !e.altKey ? stepSlot(days, stop, e.key) : null
    if (!next) return
    e.preventDefault()
    onPick(next)
    box.current?.querySelector<HTMLElement>(`[data-slot="${slotId(next)}"]`)?.focus()
  }
  return (
    <div ref={box} role="grid" aria-label={t('skillhub.usage_grid')} data-testid="usage-grid" onKeyDown={onKeyDown} className={cn('flex flex-col rounded-lg border border-line bg-panel px-3.5 py-3', tall ? 'gap-1' : 'gap-0.5')}>
      <div aria-hidden className="flex gap-1 text-min text-ink2 tabular-nums">
        <span className={COLS.day} />
        {HOURS.map((h) => (
          <span key={h} className="min-w-0 flex-1 text-center">
            {h % LABELED_HOURS ? null : h}
          </span>
        ))}
        <span className={COLS.total} />
      </div>
      {days.map((d) => (
        <DayRow key={d.day} d={d} peak={peak} tall={tall} picked={slot?.day === d.day ? slot.hour : undefined} stop={stop?.day === d.day ? stop.hour : undefined} onPick={pick} />
      ))}
    </div>
  )
}

/** `picked` · `stop` 은 이 줄에 있을 때만: 시각이거나, 날짜 칸이면 null */
interface RowProps {
  d: HubUsageDay
  peak: number
  tall: boolean
  picked: number | null | undefined
  stop: number | null | undefined
  onPick: (s: Slot) => void
}

const DayRow = React.memo(function DayRow({ d, peak, tall, picked, stop, onPick }: RowProps) {
  const t = useT()
  const { date, ...parts } = dayParts(d.day, getLang())
  const calls = (n: number) => t('skillhub.calls', { n })
  const cell = (hour: number | null) => ({
    type: 'button' as const,
    'data-slot': slotId({ day: d.day, hour }),
    'data-calls': hour === null ? d.calls : d.hours[hour],
    'aria-selected': picked === hour,
    tabIndex: stop === hour ? 0 : -1,
    onClick: () => onPick({ day: d.day, hour }),
  })
  return (
    <div role="row" data-day={d.day} className="flex items-center gap-1">
      <button
        {...cell(null)}
        role="rowheader"
        aria-label={t('skillhub.usage_at_day', { day: t('skillhub.usage_day', { date, weekday: parts.weekday }), calls: calls(d.calls) })}
        className={cn(COLS.day, 'cursor-default rounded-sm text-left text-meta whitespace-nowrap text-ink tabular-nums hover:bg-hover', tall ? 'h-6 px-1.5' : 'h-4 px-1.5 text-min', picked === null && PICKED)}
      >
        {t('skillhub.usage_row_day', parts)}
      </button>
      {HOURS.map((h) => {
        const n = d.hours[h] ?? 0
        const label = t('skillhub.usage_cell', { date, hour: h, calls: calls(n) })
        return (
          <Tooltip key={h} content={label} side="top">
            <button {...cell(h)} role="gridcell" aria-label={label} data-heat={heatLevel(n, peak)} className={cn('min-w-0 flex-1 cursor-default rounded-sm hover:ring-1 hover:ring-ring', tall ? 'h-6' : 'h-4', HEAT[heatLevel(n, peak)], picked === h && PICKED)} />
          </Tooltip>
        )
      })}
      <span role="gridcell" className={cn(COLS.total, 'text-ink2 tabular-nums', tall ? 'text-meta' : 'text-min')}>
        {calls(d.calls)}
      </span>
    </div>
  )
})

/** 표와 고른 때의 목록. `start` 면 처음부터 가장 새 날이 골라져 있고, `link` 면 줄을 눌러 그 스킬 · 서버의 상세로 간다 */
export function UsageByHour({ days, filter, picked, onPick, start, link, active }: { days: HubUsageDay[]; filter: HubEventFilter; picked: Slot | null; onPick: (s: Slot) => void; start?: boolean; link?: boolean; active: boolean }) {
  const kept = keptSlot(days, picked)
  const slot = kept ?? (start ? firstSlot(days) : null)
  return (
    <div className="flex flex-col gap-4">
      <UsageGrid days={days} slot={slot} onPick={onPick} />
      {slot ? <UsageEvents slot={slot} calls={slotCalls(days, slot)} filter={filter} link={link} active={active} /> : null}
    </div>
  )
}

function UsageEvents({ slot, calls, filter, link, active }: { slot: Slot; calls: number; filter: HubEventFilter; link?: boolean; active: boolean }) {
  const t = useT()
  const asked = JSON.stringify([slot, filter])
  const [room, setRoom] = React.useState({ asked, limit: PAGE })
  const limit = room.asked === asked ? room.limit : PAGE
  const q = useLatest('skillhub.events', { ...filter, day: slot.day, ...(slot.hour === null ? {} : { hour: slot.hour }), limit }, { active, scopes: ['skillhub'] })
  const { date, weekday } = dayParts(slot.day, getLang())
  const when = { day: t('skillhub.usage_day', { date, weekday }), calls: t('skillhub.calls', { n: calls }) }
  const items = q.data?.items ?? []
  return (
    <Section title={slot.hour === null ? t('skillhub.usage_at_day', when) : t('skillhub.usage_at_hour', { ...when, hour: slot.hour })}>
      {q.error ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : !q.data ? (
        <SkeletonList rows={3} />
      ) : items.length ? (
        <div className="flex flex-col gap-3">
          <ListBox data-testid="usage-events" className="grid grid-cols-[auto_auto_minmax(0,1fr)_auto] divide-y divide-line rounded-lg border border-line bg-panel">
            {items.map((e) => (
              <EventRow key={e.id} e={e} link={link} />
            ))}
          </ListBox>
          {!q.data.more ? null : items.length < limit ? (
            // 서버가 한 번에 주는 줄의 한도에 닿았다
            <p className="text-center text-meta text-ink2">{t('skillhub.usage_clipped', { shown: items.length, total: calls })}</p>
          ) : (
            <MoreButton left={calls - items.length} onMore={() => setRoom({ asked, limit: limit + PAGE })} />
          )}
        </div>
      ) : (
        <p className="text-sub text-ink2">{t('skillhub.usage_none')}</p>
      )}
    </Section>
  )
}

function EventRow({ e, link }: { e: HubEvent; link?: boolean }) {
  const t = useT()
  const line = 'col-span-full grid grid-cols-subgrid items-center gap-3 px-3 py-1.5'
  const body = (
    <>
      <span className="text-meta text-ink2 tabular-nums">{e.time}</span>
      <Badge tone="outline" className="justify-self-start">
        {t(e.kind === 'skill' ? 'skillhub.kind_skill' : 'skillhub.tab_mcp')}
      </Badge>
      <span className="flex min-w-0 items-baseline gap-1.5 text-sub text-ink">
        <span className="truncate">{e.name}</span>
        {e.tool ? (
          <>
            <span className="text-ink2">·</span>
            <span className="truncate font-mono text-meta text-ink2">{e.tool}</span>
          </>
        ) : null}
      </span>
      <span className="flex justify-end">
        <AgentLabel agent={e.agent} />
      </span>
    </>
  )
  const { key } = e
  if (!link || !key)
    return (
      <div data-event={e.id} className={line}>
        {body}
      </div>
    )
  return (
    <HubRow data-event={e.id} onOpen={() => go(hubRoute('usage', e.kind === 'skill' ? key : serverKey(key)))} className={line}>
      {body}
    </HubRow>
  )
}

/** 상세의 「시간별」. 여러 에이전트가 읽는 같은 폴더면 그 줄의 key 를 모두 준다 */
export function HourSection({ keys, active }: { keys: string[]; active: boolean }) {
  const t = useT()
  const q = useLatest('skillhub.usage', { days: DETAIL_DAYS, keys }, { active, scopes: ['skillhub'] })
  const [picked, setPicked] = React.useState<Slot | null>(null)
  return (
    <Section title={t('skillhub.hours_title')}>
      {q.error && !q.data ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : !q.data ? (
        <SkeletonList rows={3} />
      ) : q.data.calls ? (
        <UsageByHour days={q.data.days} filter={{ keys }} picked={picked} onPick={setPicked} active={active} />
      ) : (
        <p className="text-sub text-ink2">{t('skillhub.hours_empty')}</p>
      )}
    </Section>
  )
}
