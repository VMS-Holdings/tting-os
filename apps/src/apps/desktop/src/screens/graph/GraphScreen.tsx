// Graph: 왼쪽 검색 · 필터 · 토픽 · 허브 / 가운데 캔버스 + 품질 HUD / 오른쪽 검사 칸
import {
  Button,
  EdgeLine,
  EmptyState,
  ErrorLine,
  FilterChip,
  HudBar,
  HudMetric,
  IconButton,
  Input,
  KindDot,
  ListRow,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  Spinner,
  Switch,
  toast,
  GRAPH_EDGE_TOKENS,
} from '@tting-task-manager/ui'
import { Maximize2, Minus, Plus, RefreshCw, Search, Waypoints } from 'lucide-react'
import * as React from 'react'
import type { KnowledgeHealth } from '../../api-types'
import { ago, useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import { act, useLatest } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { go, type ScreenProps } from '../../shell/nav'
import { useTheme } from '../../shell/theme'
import { clusterSummary, communitiesOf, communityOfNode, proposalsCount } from './communities'
import { emptyKind } from './empty'
import { Inspector } from './Inspector'
import { ENTITY_TYPES, isEntityCluster, STATEMENT_TYPES } from './kinds'
import { layoutGraph } from './layout'
import { type CanvasApi, MemoryCanvas } from './MemoryCanvas'

const TIERS = ['all', 'hot', 'warm', 'cold'] as const

export default function GraphScreen({ route, active }: ScreenProps) {
  const t = useT()
  const { theme } = useTheme()
  const [tier, setTier] = React.useState<(typeof TIERS)[number]>('all')
  const [types, setTypes] = React.useState<Set<string>>(new Set())
  const [edgeKinds, setEdgeKinds] = React.useState<Set<string>>(new Set(GRAPH_EDGE_TOKENS))
  const [semanticLines, setSemanticLines] = React.useState(true)
  const [selected, setSelected] = React.useState<string | null>(route.key ?? null)
  const api = React.useRef<CanvasApi>(null)

  React.useEffect(() => {
    if (route.key) setSelected(route.key)
  }, [route.key])
  // 주소로 들어온 노드는 배치가 끝나면 그쪽으로
  const flewTo = React.useRef<string | null>(null)

  const args = React.useMemo(() => ({ ...(types.size ? { types: [...types] } : {}), ...(tier !== 'all' ? { tier } : {}) }), [types, tier])
  const graph = useLatest('knowledge.graph', args, { active, scopes: ['knowledge'] })
  const health = useLatest('knowledge.health', {}, { active, scopes: ['knowledge'] })
  // 보이는 자료를 받았을 때의 거르기. 거르기를 풀고 새 자료를 기다리는 동안 빈 화면 문구가 먼저 바뀌지 않게 한다
  const [shown, setShown] = React.useState({ data: graph.data, args })
  if (shown.data !== graph.data) setShown({ data: graph.data, args })

  const layout = React.useMemo(() => {
    const g = graph.data
    if (!g) return null
    return layoutGraph(g.nodes, g.edges)
  }, [graph.data])
  React.useEffect(() => {
    if (!layout || !route.key || flewTo.current === route.key) return
    const p = layout.byKey.get(route.key)
    if (!p) return
    flewTo.current = route.key
    const h = setTimeout(() => api.current?.flyTo(p.x, p.y, 70), 120)
    return () => clearTimeout(h)
  }, [layout, route.key])
  const entitiesLabel = t('graph.entities')
  const clusterName = (c: { id: string; label: string }) => (isEntityCluster(c.id) ? entitiesLabel : c.label)
  const clusterLabels = React.useMemo(
    () => new Map((graph.data?.clusters ?? []).map((c) => [c.id, isEntityCluster(c.id) ? entitiesLabel : c.label])),
    [graph.data, entitiesLabel],
  )
  const communities = React.useMemo(() => communitiesOf(graph.data), [graph.data])

  const select = (key: string | null) => {
    setSelected(key)
    go(key ? { screen: 'graph', key } : { screen: 'graph' })
  }
  const focusNode = (key: string) => {
    flewTo.current = key
    select(key)
    const p = layout?.byKey.get(key)
    if (p) api.current?.flyTo(p.x, p.y, 60)
  }

  const [refreshing, setRefreshing] = React.useState(false)
  const refresh = async () => {
    setRefreshing(true)
    const r = await act('knowledge.refresh', {})
    setRefreshing(false)
    if (r !== undefined) {
      toast(t('graph.refreshed'), { level: 'ok' })
      health.reload()
      graph.reload()
    }
  }

  const toggle = (set: Set<string>, v: string) => {
    const n = new Set(set)
    if (n.has(v)) n.delete(v)
    else n.add(v)
    return n
  }

  return (
    <Screen title={t('graph.title')} description={graph.data ? t('graph.nodes', { n: graph.data.nodes.length }) : undefined}>
      <div className="flex min-h-0 flex-1">
        <aside className="flex h-full w-pane-lg shrink-0 flex-col border-r border-line bg-bg">
          <ScrollArea className="flex-1">
            <div className="flex flex-col gap-4 px-3 py-3">
              <KnowledgeSearch active={active} onPick={focusNode} />

              <Section title={t('graph.tier')}>
                <Segmented
                  aria-label={t('graph.tier')}
                  value={tier}
                  onChange={setTier}
                  options={TIERS.map((x) => ({ value: x, label: x === 'all' ? t('graph.tier_all') : t(`graph.tier_${x}`) }))}
                />
              </Section>
              <Section title={t('graph.entities')} bodyClassName="flex flex-wrap gap-1.5">
                {ENTITY_TYPES.map((ty) => (
                  <FilterChip key={ty} active={types.has(ty)} onClick={() => setTypes((s) => toggle(s, ty))} data-testid={`entity-type-${ty}`}>
                    <KindDot type={ty} />
                    {t(`graph.type_${ty}`)}
                  </FilterChip>
                ))}
              </Section>
              <Section title={t('graph.types')} bodyClassName="flex flex-wrap gap-1.5">
                {STATEMENT_TYPES.map((ty) => (
                  <FilterChip key={ty} active={types.has(ty)} onClick={() => setTypes((s) => toggle(s, ty))}>
                    <KindDot type={ty} />
                    {t(`graph.type_${ty}`)}
                  </FilterChip>
                ))}
              </Section>
              <Section title={t('graph.lineage')} bodyClassName="flex flex-wrap gap-1.5">
                {GRAPH_EDGE_TOKENS.map((k) => (
                  <FilterChip key={k} active={edgeKinds.has(k)} onClick={() => setEdgeKinds((s) => toggle(s, k))}>
                    <EdgeLine kind={k} />
                    {t(`graph.edge_${k}`)}
                  </FilterChip>
                ))}
              </Section>

              <Section title={t('graph.clusters')} count={graph.data?.clusters.length} bodyClassName="flex flex-col">
                {graph.data ? (
                  graph.data.clusters.map((c) => (
                    <ListRow
                      key={c.id}
                      className="min-h-8 py-1"
                      title={clusterName(c)}
                      subtitle={clusterSummary(c) ? <span className="line-clamp-2" title={clusterSummary(c)!}>{clusterSummary(c)}</span> : undefined}
                      meta={<span className="text-meta tabular-nums">{c.size}</span>}
                      onClick={() => {
                        const cc = layout?.clusters.find((x) => x.id === c.id)
                        if (cc) api.current?.flyTo(cc.x, cc.y, cc.r)
                      }}
                    />
                  ))
                ) : (
                  <SkeletonList rows={4} />
                )}
              </Section>
              {communities.length ? (
                <Section title={t('graph.communities')} count={communities.length} bodyClassName="flex flex-col">
                  {communities.map((c) => (
                    <ListRow
                      key={c.id}
                      className="min-h-9 py-1.5"
                      selected={selected === c.key}
                      title={c.label}
                      subtitle={c.summary ? <span className="line-clamp-2" title={c.summary}>{c.summary}</span> : undefined}
                      meta={<span className="text-meta tabular-nums">{c.size}</span>}
                      onClick={() => focusNode(c.key)}
                    />
                  ))}
                </Section>
              ) : null}
              <Section title={t('graph.hubs')} bodyClassName="flex flex-col">
                {(graph.data?.hubs ?? []).map((h) => {
                  const n = layout?.byKey.get(h.key)?.node
                  return (
                    <ListRow
                      key={h.key}
                      className="min-h-8 py-1"
                      selected={selected === h.key}
                      leading={n ? <KindDot type={n.type} /> : undefined}
                      title={h.title}
                      meta={<span className="text-meta tabular-nums">{h.degree}</span>}
                      onClick={() => focusNode(h.key)}
                    />
                  )
                })}
              </Section>
            </div>
          </ScrollArea>
        </aside>

        <div className="relative min-w-0 flex-1 bg-bg">
          {graph.error ? (
            <ErrorLine className="p-6" onRetry={graph.reload} retryLabel={t('common.retry')}>
              {graph.error}
            </ErrorLine>
          ) : !layout ? (
            <div className="flex h-full items-center justify-center">
              <Spinner label={t('common.loading')} />
            </div>
          ) : !layout.nodes.length ? (
            emptyKind(shown.args) === 'filtered' ? (
              <EmptyState className="h-full" icon={<Waypoints />} title={t('graph.no_results')} />
            ) : (
              <EmptyState className="h-full" icon={<Waypoints />} title={t('graph.empty')} description={t('graph.empty_hint')} />
            )
          ) : (
            <MemoryCanvas
              layout={layout}
              edges={graph.data!.edges}
              clusterLabels={clusterLabels}
              selected={selected}
              onSelect={select}
              semantic={semanticLines}
              edgeKinds={edgeKinds}
              theme={theme}
              apiRef={api}
              label={t('graph.canvas_label')}
            />
          )}
          <div className="pointer-events-none absolute inset-x-3 top-3 flex">
            <Hud health={health.data} />
          </div>
          <div className="pointer-events-none absolute right-3 bottom-3 flex items-end gap-2">
            <HudBar className="gap-2 py-1">
              <label className="inline-flex items-center gap-2 text-meta whitespace-nowrap text-ink2">
                <Switch checked={semanticLines} onCheckedChange={setSemanticLines} aria-label={t('graph.semantic_lines')} />
                {t('graph.semantic_lines')}
              </label>
              <Button size="sm" variant="ghost" disabled={refreshing} onClick={() => void refresh()} data-testid="kg-refresh">
                <RefreshCw className={refreshing ? 'animate-spin' : undefined} />
                {t('graph.refresh')}
              </Button>
            </HudBar>
            <HudBar className="gap-0.5 px-1 py-1">
              <IconButton size="sm" label={t('graph.zoom_in')} onClick={() => api.current?.zoom(1.4)}>
                <Plus />
              </IconButton>
              <IconButton size="sm" label={t('graph.zoom_out')} onClick={() => api.current?.zoom(1 / 1.4)}>
                <Minus />
              </IconButton>
              <IconButton size="sm" label={t('graph.fit')} onClick={() => api.current?.fit()}>
                <Maximize2 />
              </IconButton>
            </HudBar>
          </div>
        </div>

        <div className={`h-full shrink-0 overflow-hidden transition-[width] duration-200 ${selected ? 'w-inspector' : 'w-0'}`}>
          {selected ? (
            <Inspector nodeKey={selected} active={active} community={communityOfNode(graph.data, selected)} onClose={() => select(null)} onPick={focusNode} />
          ) : null}
        </div>
      </div>
    </Screen>
  )
}

function Hud({ health }: { health: KnowledgeHealth | undefined }) {
  const t = useT()
  if (!health) return <HudBar><Spinner className="size-3.5" label={t('common.loading')} /></HudBar>
  const a = health.accuracy
  const c = health.completeness
  const pct = (x: number) => Math.round(x * 100)
  return (
    <HudBar className="min-w-0 flex-wrap gap-x-3 gap-y-0.5">
      <HudMetric
        label={t('graph.hud_accuracy')}
        tone={a.validation_errors ? 'danger' : a.open_conflicts || a.validation_warnings ? 'warn' : 'ok'}
        value={t('graph.hud_errors', { n: a.validation_errors, w: a.validation_warnings, c: a.open_conflicts })}
      />
      <HudMetric
        label={t('graph.hud_completeness')}
        tone={c.orphan_node_rate > 0.1 ? 'warn' : 'ok'}
        value={t('graph.hud_complete', { u: pct(c.urn_id_fill_rate), e: pct(c.embedding_coverage_rate) })}
      />
      <HudMetric
        label={t('graph.hud_timeliness')}
        tone={health.timeliness.stale_concepts > 20 ? 'warn' : 'ok'}
        value={`${health.timeliness.tiers.hot}/${health.timeliness.tiers.warm}/${health.timeliness.tiers.cold} · ${t('graph.hud_stale', { n: health.timeliness.stale_concepts })}`}
      />
      {health.entities ? (
        <HudMetric
          label={t('graph.entities')}
          tone={health.entities.unlinked_claims * 2 > health.entities.claims ? 'warn' : 'ok'}
          value={t('graph.hud_entities', { n: health.entities.total, u: health.entities.unlinked_claims })}
        />
      ) : null}
      {proposalsCount(health) ? (
        <HudMetric label={t('graph.hud_evolution')} tone="warn" value={t('graph.hud_proposals', { n: proposalsCount(health) })} />
      ) : null}
      <span className="text-meta text-ink2">{ago(health.checked_at)}</span>
    </HudBar>
  )
}

const SEARCH_DELAY_MS = 250

/** 의미 + 낱말 검색 (입력을 멈추면 부른다) */
function KnowledgeSearch({ active, onPick }: { active: boolean; onPick: (key: string) => void }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const [semantic, setSemantic] = React.useState(true)
  const query = useDebounced(q.trim(), SEARCH_DELAY_MS)
  const search = useLatest('knowledge.search', { q: query, limit: 12, semantic }, { active, skip: !query })
  const hits = q.trim() && query ? (search.data?.items ?? null) : null
  const busy = !!q.trim() && (q.trim() !== query || search.loading)
  return (
    <div className="flex flex-col gap-2">
      <Input icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('graph.search_placeholder')} aria-label={t('graph.search_placeholder')} data-testid="graph-search" />
      <label className="flex items-center gap-2 px-0.5 text-meta text-ink2">
        <Switch checked={semantic} onCheckedChange={setSemantic} aria-label={t('graph.semantic')} />
        {t('graph.semantic')}
        <span className="flex-1" />
        {busy ? <Spinner className="size-3" label={t('common.loading')} /> : null}
      </label>
      {q.trim() && search.error ? (
        <ErrorLine onRetry={search.reload} retryLabel={t('common.retry')}>
          {search.error}
        </ErrorLine>
      ) : null}
      {hits ? (
        <Section title={t('graph.results')} count={hits.length} bodyClassName="flex flex-col">
          {hits.length === 0 ? (
            <p className="px-1 py-2 text-meta text-ink2">{t('graph.no_results')}</p>
          ) : (
            hits.map((h) => (
              <ListRow
                key={h.key}
                className="min-h-9 py-1.5"
                leading={<KindDot type={h.type} />}
                title={h.title}
                subtitle={h.snippet}
                meta={<span className="text-meta tabular-nums">{h.score.toFixed(2)}</span>}
                onClick={() => onPick(h.key)}
              />
            ))
          )}
        </Section>
      ) : null}
    </div>
  )
}
