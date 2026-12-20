// CLI 목록 위의 거르기 줄: 스킬 · MCP 고르기 · 에이전트 칩 · (스킬) 안 쓴 것만 · 정렬.
import { FilterChip, Segmented, Select } from '@tting-task-manager/ui'
import type { AgentProvider } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { CLI_LISTS, type CliList, type HubFilter, type ProviderMap, shownAgents, SKILL_SORTS, type SkillSort } from './model'

export function FilterBar({
  list,
  onList,
  totals,
  filter,
  onChange,
  providers,
  counts,
}: {
  list: CliList
  onList: (l: CliList) => void
  totals: Record<CliList, number>
  filter: HubFilter
  onChange: (f: HubFilter) => void
  providers: ProviderMap
  counts: Record<AgentProvider, number>
}) {
  const t = useT()
  return (
    <div data-testid="skills-toolbar" className="flex flex-wrap items-center gap-2">
      <Segmented
        value={list}
        onChange={onList}
        options={CLI_LISTS.map((l) => ({ value: l, label: `${t(l === 'skills' ? 'skillhub.tab_skills' : 'skillhub.tab_mcp')} ${totals[l]}` }))}
        aria-label={t('skillhub.usage_kind')}
      />
      <div role="group" aria-label={t('skillhub.filter_agent')} className="flex flex-wrap items-center gap-1.5">
        <FilterChip active={filter.provider === null} count={totals[list]} onClick={() => onChange({ ...filter, provider: null })}>
          {t('skillhub.all')}
        </FilterChip>
        {shownAgents(providers).map((a) => {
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
      {list === 'skills' ? (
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
