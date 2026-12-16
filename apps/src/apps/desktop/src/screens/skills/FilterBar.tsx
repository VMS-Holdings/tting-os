// 목록 위의 거르기 줄: 검색 · 에이전트 칩 · (스킬 탭) 안 쓴 것만 · 정렬.
import { FilterChip, Input, Select } from '@tting-os/ui'
import { Search } from 'lucide-react'
import type { AgentProvider } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { AGENTS } from '../../parts/agents'
import { type HubFilter, type HubTab, type ProviderMap, SKILL_SORTS, type SkillSort } from './model'

export function FilterBar({
  tab,
  filter,
  onChange,
  providers,
  counts,
  total,
}: {
  tab: HubTab
  filter: HubFilter
  onChange: (f: HubFilter) => void
  providers: ProviderMap
  counts: Record<AgentProvider, number>
  total: number
}) {
  const t = useT()
  return (
    <div data-testid="skills-toolbar" className="flex flex-wrap items-center gap-2">
      <div className="max-w-60 min-w-40 flex-1">
        <Input icon={<Search />} value={filter.q} onChange={(e) => onChange({ ...filter, q: e.target.value })} placeholder={t('skillhub.search')} aria-label={t('skillhub.search')} />
      </div>
      <div role="group" aria-label={t('skillhub.filter_agent')} className="flex flex-wrap items-center gap-1.5">
        <FilterChip active={filter.provider === null} count={total} onClick={() => onChange({ ...filter, provider: null })}>
          {t('skillhub.all')}
        </FilterChip>
        {AGENTS.map((a) => {
          const here = providers[a].installed
          return (
            <FilterChip
              key={a}
              data-agent-filter={a}
              active={filter.provider === a}
              disabled={!here}
              count={here ? counts[a] : undefined}
              onClick={() => onChange({ ...filter, provider: a })}
              className="disabled:pointer-events-none disabled:opacity-60"
            >
              <AgentMark agent={a} size="plain" />
              {here ? null : <span className="font-normal">{t('skillhub.not_installed')}</span>}
            </FilterChip>
          )
        })}
      </div>
      {tab === 'skills' ? (
        <div className="ml-auto flex items-center gap-1.5">
          <FilterChip active={filter.unused} onClick={() => onChange({ ...filter, unused: !filter.unused })} data-testid="skills-unused">
            {t('skillhub.unused_only')}
          </FilterChip>
          <Select
            size="sm"
            className="w-44"
            aria-label={t('skillhub.sort')}
            value={filter.sort}
            onValueChange={(v) => onChange({ ...filter, sort: v as SkillSort })}
            options={SKILL_SORTS.map((s) => ({ value: s, label: t(`skillhub.sort_${s}`) }))}
          />
        </div>
      ) : null}
    </div>
  )
}
