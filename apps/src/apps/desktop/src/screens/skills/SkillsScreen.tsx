// 스킬 화면: 코딩 에이전트의 스킬 · MCP 서버 · 사용 기록 · 보관함. 탭은 route.tab, 연 스킬 · 서버는 route.key 이고 상세는 그 자리에서 열린다.
import { Banner, Button, EmptyState, ErrorLine, ScrollArea, SkeletonList, Tabs, TabsList, TabsTrigger, cn } from '@tting-os/ui'
import { Bookmark, RefreshCw, Server, WandSparkles } from 'lucide-react'
import * as React from 'react'
import type { HubScan } from '../../api-types'
import { ago, type MsgKey, useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { useHubActions, useReviews } from './actions'
import { useCollapsed } from './collapsed'
import { LibraryColumns, LibraryRows } from './LibraryRows'
import { McpDetail } from './McpDetail'
import { McpColumns, McpRows } from './McpRows'
import { agentCounts, filterLibrary, filterLines, filterMcp, groupSkills, hasUsage, type HubFilter, type HubTab, hubRoute, isFiltered, libraryName, lineWith, mergeSkills, NO_FILTER, PAGE, pageGroups, providerMap, reviewCounts, TABS, tabOf, useOf } from './model'
import { MoreButton } from './parts'
import { SkillDetail } from './SkillDetail'
import { SkillColumns, SkillGroups } from './SkillRows'
import { FilterBar } from './FilterBar'

const SCAN_POLL_MS = 3000
/** 제목 줄이 좁으면 읽은 때와 단추의 글자부터 감춘다 */
const HEAD_EXTRA = 'hidden @3xl/head:inline group-data-[tight]/head:hidden'
const EMPTY: Record<HubTab, { icon: React.ReactNode; title: MsgKey; hint: MsgKey }> = {
  skills: { icon: <WandSparkles />, title: 'skillhub.skills_empty', hint: 'skillhub.skills_empty_hint' },
  mcp: { icon: <Server />, title: 'skillhub.mcp_empty', hint: 'skillhub.mcp_empty_hint' },
  library: { icon: <Bookmark />, title: 'skillhub.library_empty', hint: 'skillhub.library_empty_hint' },
}
const FRAME = 'mx-auto flex w-full max-w-page-full flex-col px-screen-x'

export default function SkillsScreen({ route, active }: ScreenProps) {
  const t = useT()
  const [scanning, setScanning] = React.useState(false)
  const overview = useLatest('skillhub.overview', {}, { active, scopes: ['skillhub'], pollMs: scanning ? SCAN_POLL_MS : undefined })
  const data = overview.data
  React.useEffect(() => setScanning(!!data?.scan.running), [data?.scan.running])
  const [filter, setFilter] = React.useState(NO_FILTER)
  const [limit, setLimit] = React.useState(PAGE)
  const [collapsed, toggle] = useCollapsed()
  const actions = useHubActions(overview.reload)
  const reviews = useReviews(overview.reload)
  const tab = tabOf(route.tab)
  const opened = route.key

  const providers = React.useMemo(() => providerMap(data?.providers), [data?.providers])
  const lines = React.useMemo(() => mergeSkills(data?.skills ?? [], providers), [data?.skills, providers])
  const kept = React.useMemo(() => filterLines(lines, filter), [lines, filter])
  const groups = React.useMemo(() => groupSkills(kept, filter.sort), [kept, filter.sort])
  const servers = React.useMemo(() => filterMcp(data?.mcp ?? [], filter), [data?.mcp, filter])
  const library = React.useMemo(() => filterLibrary(data?.library ?? [], filter), [data?.library, filter])
  const totals: Record<HubTab, number> = { skills: lines.length, mcp: data?.mcp.length ?? 0, library: data?.library.length ?? 0 }
  const found = { skills: groups.length, mcp: servers.length, library: library.length }[tab]
  const page = pageGroups(groups, collapsed, limit)
  const firstScan = tab !== 'library' && !!data?.scan.running && !hasUsage(data)
  const toReview = tab === 'skills' ? reviewCounts(kept) : tab === 'mcp' ? reviewCounts(servers.map((m) => ({ use: useOf(m.usage), reads: providers[m.provider].usage !== 'none' }))) : null

  const change = (f: HubFilter) => {
    setFilter(f)
    setLimit(PAGE)
  }
  const rescan = async () => {
    const scan = await act('skillhub.rescan', {})
    if (scan) overview.set((d) => d && { ...d, scan })
  }
  const open = (key: string) => go(hubRoute(tab, key))

  return (
    <Tabs value={tab} onValueChange={(v) => (setLimit(PAGE), go(hubRoute(tabOf(v))))} className="flex min-h-0 flex-1 flex-col">
      <Screen
        head="search"
        title={t('skillhub.title')}
        description={opened ? undefined : t('skillhub.description')}
        lead={
          opened ? undefined : (
            <TabsList className="border-b-0" aria-label={t('skillhub.title')}>
              {TABS.map((id) => (
                <TabsTrigger key={id} value={id} count={data ? totals[id] : undefined} data-testid={`skills-tab-${id}`}>
                  {t(`skillhub.tab_${id}`)}
                </TabsTrigger>
              ))}
            </TabsList>
          )
        }
        actions={opened ? undefined : <ScanControls scan={data?.scan} onRescan={rescan} />}
      >
        <div hidden={!!opened} className="flex min-h-0 flex-1 flex-col">
          <div className={cn(FRAME, 'shrink-0 gap-3 pt-3 pb-1.5')}>
            <FilterBar tab={tab} filter={filter} onChange={change} providers={providers} counts={agentCounts(tab, lines, data ?? { mcp: [], library: [] })} total={totals[tab]} />
            {found && toReview ? (
              <p data-testid="skills-review" className="text-meta text-ink2 tabular-nums">
                {`${t('skillhub.summary_never', { n: toReview.never })} · ${t('skillhub.summary_stale', { n: toReview.stale })}`}
              </p>
            ) : null}
            {!found ? null : tab === 'skills' ? <SkillColumns /> : tab === 'mcp' ? <McpColumns /> : <LibraryColumns providers={providers} />}
          </div>
          <ScrollArea key={tab} className="flex-1">
            <div className={cn(FRAME, 'gap-3 pb-6')}>
              {overview.error ? (
                <ErrorLine onRetry={overview.reload} retryLabel={t('common.retry')}>
                  {overview.error}
                </ErrorLine>
              ) : null}
              {!data ? (
                overview.error ? null : (
                  <SkeletonList rows={8} />
                )
              ) : !totals[tab] ? (
                firstScan ? (
                  <EmptyState icon={<RefreshCw />} title={t('skillhub.first_scan')} description={t('skillhub.first_scan_hint')} />
                ) : (
                  <EmptyState icon={EMPTY[tab].icon} title={t(EMPTY[tab].title)} description={t(EMPTY[tab].hint)} />
                )
              ) : (
                <>
                  {firstScan ? (
                    <Banner tone="info" title={t('skillhub.first_scan')}>
                      {t('skillhub.first_scan_hint')}
                    </Banner>
                  ) : null}
                  {!found ? (
                    <EmptyState
                      compact
                      title={t('skillhub.filter_empty')}
                      action={
                        isFiltered(filter) ? (
                          <Button size="sm" onClick={() => change(NO_FILTER)}>
                            {t('skillhub.filter_clear')}
                          </Button>
                        ) : undefined
                      }
                    />
                  ) : tab === 'skills' ? (
                    <>
                      <SkillGroups shown={page.shown} collapsed={collapsed} onToggle={toggle} onOpen={open} />
                      <MoreButton left={page.left} onMore={() => setLimit(limit + PAGE)} />
                    </>
                  ) : tab === 'mcp' ? (
                    <McpRows servers={servers} providers={providers} onOpen={open} />
                  ) : (
                    <LibraryRows library={library} providers={providers} actions={actions} onOpen={open} />
                  )}
                </>
              )}
            </div>
          </ScrollArea>
        </div>
        {opened && tab === 'mcp' ? (
          <McpDetail key={opened} mcpKey={opened} providers={providers} active={active} />
        ) : opened ? (
          <SkillDetail
            key={opened}
            skillKey={opened}
            tab={tab}
            line={lineWith(lines, opened)}
            saved={data?.library.find((l) => l.name === libraryName(opened))}
            providers={providers}
            active={active}
            actions={actions}
            reviews={reviews}
          />
        ) : null}
        {actions.dialog}
      </Screen>
    </Tabs>
  )
}

function ScanControls({ scan, onRescan }: { scan: HubScan | undefined; onRescan: () => Promise<void> }) {
  const t = useT()
  const [asking, setAsking] = React.useState(false)
  const running = !!scan?.running || asking
  const status = !scan ? '' : scan.running ? t('skillhub.scan_running') : scan.scanned_at ? t('skillhub.scan_at', { when: ago(scan.scanned_at) }) : t('skillhub.scan_never')
  const start = async () => {
    setAsking(true)
    await onRescan()
    setAsking(false)
  }
  return (
    <>
      <span role="status" data-testid="skills-scan" data-running={scan?.running || undefined} className={cn('text-meta whitespace-nowrap text-ink2', HEAD_EXTRA)}>
        {status}
      </span>
      <Button disabled={running} aria-label={t('skillhub.read_again')} title={status} onClick={() => void start()} data-testid="skills-rescan">
        <RefreshCw className={cn(running && 'animate-spin')} />
        <span className={HEAD_EXTRA}>{t('skillhub.read_again')}</span>
      </Button>
    </>
  )
}
