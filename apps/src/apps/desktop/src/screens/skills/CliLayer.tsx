// 셋째 층: CLI 에서 가져온 스킬 · MCP 서버. 처음에는 접혀 있고 머리에 수만 보인다.
import { Banner, Button, EmptyState } from '@tting-task-manager/ui'
import { RefreshCw, Server, WandSparkles } from 'lucide-react'
import * as React from 'react'
import type { HubOverview } from '../../api-types'
import { useT } from '../../i18n'
import { FilterBar } from './FilterBar'
import { Layer, type LayerProps } from './layers'
import { McpColumns, McpRows } from './McpRows'
import { agentCounts, type CliList, filterLines, filterMcp, groupSkills, hasUsage, type HubFilter, isFiltered, NO_FILTER, PAGE, pageGroups, type ProviderMap, readsOf, reviewCounts, type SkillLine, useOf } from './model'
import { MoreButton } from './parts'
import { SkillColumns, SkillGroups } from './SkillRows'

const NONE_CLOSED: ReadonlySet<string> = new Set()

export function CliLayer({ data, lines, providers, q, folding, onOpen }: LayerProps & { data: HubOverview; lines: SkillLine[]; providers: ProviderMap }) {
  const t = useT()
  const [list, setList] = React.useState<CliList>('skills')
  const [picked, setPicked] = React.useState(NO_FILTER)
  const [limit, setLimit] = React.useState(PAGE)
  const filter = React.useMemo<HubFilter>(() => ({ ...picked, q }), [picked, q])
  React.useEffect(() => setLimit(PAGE), [filter, list])

  const kept = React.useMemo(() => filterLines(lines, filter), [lines, filter])
  const groups = React.useMemo(() => groupSkills(kept, filter.sort), [kept, filter.sort])
  const servers = React.useMemo(() => filterMcp(data.mcp, filter), [data.mcp, filter])
  const searching = !!q.trim()
  const page = pageGroups(groups, searching ? NONE_CLOSED : folding.closed, limit)
  const totals: Record<CliList, number> = { skills: lines.length, mcp: data.mcp.length }
  const found: Record<CliList, number> = { skills: kept.length, mcp: servers.length }
  const reading = data.scan.running && !hasUsage(data)
  const review = reviewCounts(list === 'skills' ? kept : servers.map((m) => ({ use: useOf(m.usage), reads: readsOf(m, providers) })))

  return (
    <Layer id="cli" counts={t('skillhub.cli_counts', searching ? found : totals)} q={q} folding={folding}>
      <FilterBar list={list} onList={setList} totals={totals} filter={picked} onChange={setPicked} providers={providers} counts={agentCounts(list, lines, data.mcp)} />
      {reading && totals[list] ? (
        <Banner tone="info" title={t('skillhub.first_scan')}>
          {t('skillhub.first_scan_hint')}
        </Banner>
      ) : null}
      {found[list] ? (
        <p data-testid="skills-review" className="text-meta text-ink2 tabular-nums">
          {`${t('skillhub.summary_never', { n: review.never })} · ${t('skillhub.summary_stale', { n: review.stale })}`}
        </p>
      ) : null}
      {!totals[list] ? (
        reading ? (
          <EmptyState icon={<RefreshCw />} title={t('skillhub.first_scan')} description={t('skillhub.first_scan_hint')} />
        ) : list === 'skills' ? (
          <EmptyState icon={<WandSparkles />} title={t('skillhub.skills_empty')} description={t('skillhub.skills_empty_hint')} />
        ) : (
          <EmptyState icon={<Server />} title={t('skillhub.mcp_empty')} description={t('skillhub.mcp_empty_hint')} />
        )
      ) : !found[list] ? (
        <EmptyState
          compact
          title={t('skillhub.filter_empty')}
          action={
            isFiltered(picked) ? (
              <Button size="sm" onClick={() => setPicked({ ...NO_FILTER, sort: picked.sort })}>
                {t('skillhub.filter_clear')}
              </Button>
            ) : undefined
          }
        />
      ) : list === 'skills' ? (
        <>
          <SkillColumns />
          <SkillGroups shown={page.shown} collapsed={searching ? NONE_CLOSED : folding.closed} onToggle={folding.toggle} onOpen={onOpen} />
          <MoreButton left={page.left} onMore={() => setLimit(limit + PAGE)} />
        </>
      ) : (
        <>
          <McpColumns />
          <McpRows servers={servers} providers={providers} onOpen={onOpen} />
        </>
      )}
    </Layer>
  )
}
