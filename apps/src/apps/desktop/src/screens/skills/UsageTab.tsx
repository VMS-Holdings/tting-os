// 「사용 기록」 탭: 기간 · 종류 · 에이전트 · 검색으로 거른 날짜 × 시간 표와 고른 때의 목록.
import { Button, EmptyState, ErrorLine, FilterChip, Input, ScrollArea, Segmented, SkeletonList, cn } from '@tting-task-manager/ui'
import { History, RefreshCw, Search } from 'lucide-react'
import type { HubUsageGrid } from '../../api-types'
import { getLang, useT } from '../../i18n'
import { AgentLabel } from '../../parts/agent-mark'
import { useLatest } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { dayParts } from './format'
import { eventFilter, isUsageFiltered, NO_USAGE_FILTER, type Slot, usageAgents, USAGE_PERIODS, type UsageFilter } from './model'
import { count, FRAME } from './parts'
import { UsageByHour } from './UsageGrid'

const SEARCH_DELAY_MS = 250

/** 상세를 보고 돌아와도, 탭을 오가도 남는 것 */
export interface UsageView {
  filter: UsageFilter
  slot: Slot | null
}
export const USAGE_VIEW: UsageView = { filter: NO_USAGE_FILTER, slot: null }

export function UsageTab({ view, onView, reading, active }: { view: UsageView; onView: (v: UsageView) => void; reading: boolean; active: boolean }) {
  const t = useT()
  const { filter, slot } = view
  const q = useDebounced(filter.q.trim(), SEARCH_DELAY_MS)
  const sent = eventFilter({ ...filter, q })
  const grid = useLatest('skillhub.usage', { ...sent, days: filter.days }, { active, scopes: ['skillhub'] })
  const data = grid.data
  const change = (f: UsageFilter) => onView({ ...view, filter: f })
  return (
    <>
      <div className={cn(FRAME, 'shrink-0 gap-3 pt-3 pb-3')}>
        <UsageBar filter={filter} onChange={change} agents={data?.agents ?? []} />
        {data?.calls ? <Summary data={data} /> : null}
      </div>
      <ScrollArea className="flex-1">
        <div className={cn(FRAME, 'gap-3 pb-6')}>
          {grid.error ? (
            <ErrorLine onRetry={grid.reload} retryLabel={t('common.retry')}>
              {grid.error}
            </ErrorLine>
          ) : null}
          {!data ? (
            grid.error ? null : (
              <SkeletonList rows={8} />
            )
          ) : !data.first_day ? (
            reading ? (
              <EmptyState icon={<RefreshCw />} title={t('skillhub.first_scan')} description={t('skillhub.first_scan_hint')} />
            ) : (
              <EmptyState icon={<History />} title={t('skillhub.usage_empty')} description={t('skillhub.usage_empty_hint')} />
            )
          ) : !data.calls && isUsageFiltered(filter) ? (
            <EmptyState
              compact
              title={t('skillhub.filter_empty')}
              action={
                <Button size="sm" onClick={() => change({ ...NO_USAGE_FILTER, days: filter.days })}>
                  {t('skillhub.filter_clear')}
                </Button>
              }
            />
          ) : (
            <UsageByHour days={data.days} filter={sent} picked={slot} onPick={(s) => onView({ filter, slot: s })} start link active={active} />
          )}
        </div>
      </ScrollArea>
    </>
  )
}

function Summary({ data }: { data: HubUsageGrid }) {
  const t = useT()
  return (
    <p data-testid="usage-summary" className="text-meta text-ink2 tabular-nums">
      <span className="font-medium text-ink">{t('skillhub.calls', { n: data.calls })}</span>
      {` · ${t('skillhub.usage_split', { skills: count(data.skills), mcp: count(data.mcp) })}`}
      {data.first_day ? ` · ${t('skillhub.usage_since', { date: dayParts(data.first_day, getLang()).date })}` : null}
    </p>
  )
}

const ALL = 'all'

function UsageBar({ filter, onChange, agents }: { filter: UsageFilter; onChange: (f: UsageFilter) => void; agents: HubUsageGrid['agents'] }) {
  const t = useT()
  return (
    <div data-testid="usage-toolbar" className="flex flex-wrap items-center gap-2">
      <div className="max-w-60 min-w-40 flex-1">
        <Input icon={<Search />} value={filter.q} onChange={(e) => onChange({ ...filter, q: e.target.value })} placeholder={t('skillhub.usage_search')} aria-label={t('skillhub.usage_search')} />
      </div>
      <Segmented
        aria-label={t('skillhub.usage_period')}
        value={String(filter.days)}
        onChange={(v) => onChange({ ...filter, days: USAGE_PERIODS.find((d) => String(d) === v) ?? filter.days })}
        options={USAGE_PERIODS.map((d) => ({ value: String(d), label: t('skillhub.usage_days', { n: d }) }))}
      />
      <Segmented
        aria-label={t('skillhub.usage_kind')}
        value={filter.kind ?? ALL}
        onChange={(v) => onChange({ ...filter, kind: v === ALL ? null : v })}
        options={[
          { value: ALL, label: t('skillhub.all') },
          { value: 'skill', label: t('skillhub.tab_skills') },
          { value: 'mcp', label: t('skillhub.tab_mcp') },
        ]}
      />
      <div role="group" aria-label={t('skillhub.filter_agent')} className="flex flex-wrap items-center gap-1.5">
        <FilterChip active={filter.agent === null} count={agents.reduce((n, a) => n + a.calls, 0)} onClick={() => onChange({ ...filter, agent: null })}>
          {t('skillhub.all')}
        </FilterChip>
        {usageAgents(agents, filter.agent).map((a) => (
          <FilterChip key={a.agent} data-agent-filter={a.agent} active={filter.agent === a.agent} count={a.calls} onClick={() => onChange({ ...filter, agent: a.agent })}>
            <AgentLabel agent={a.agent} size="plain" />
          </FilterChip>
        ))}
      </div>
    </div>
  )
}
