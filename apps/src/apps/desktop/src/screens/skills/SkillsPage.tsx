// 설정 → 스킬. 위에서부터 역할 · 앱 지침(접힘) · 내 디렉토리 · CLI 에서 가져온 것(접힘) 층이고, 옆 탭은 사용 기록이다.
// 탭은 `route.doc`, 연 스킬 · 서버는 `route.key` 이고 상세는 그 자리에서 열린다. `route.doc` 이 setup 이면 「CLI 에 설치」 창을 띄운다.
import { Button, ErrorLine, Input, ScrollArea, SkeletonList, Tabs, TabsList, TabsTrigger, cn } from '@tting-task-manager/ui'
import { RefreshCw, Search, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { HubScan } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { CLI_SETUP, go, replace, type Route } from '../../shell/nav'
import { useHubActions, useReviews } from './actions'
import { CliLayer } from './CliLayer'
import { useFolding } from './collapsed'
import { MineLayer, OwnLayer } from './layers'
import { McpDetail } from './McpDetail'
import type { KeptSkill } from './AddSkillDialog'
import { hasUsage, hubRoute, lineWith, mergeSkills, providerMap, roleSkillOf, serverOf, sourceLabel, TABS, tabOf } from './model'
import { FRAME } from './parts'
import { RolesLayer } from './RolesLayer'
import { RoleSkillDetail } from './RoleSkillDetail'
import { SetupDialog } from './SetupDialog'
import { SkillDetail } from './SkillDetail'
import { USAGE_VIEW, UsageTab } from './UsageTab'

const SCAN_POLL_MS = 3000

export function SkillsPage({ route }: { route: Route }) {
  const t = useT()
  const [scanning, setScanning] = React.useState(false)
  const overview = useLatest('skillhub.overview', {}, { scopes: ['skillhub', 'settings'], pollMs: scanning ? SCAN_POLL_MS : undefined })
  const data = overview.data
  React.useEffect(() => setScanning(!!data?.scan.running), [data?.scan.running])
  const [q, setQ] = React.useState('')
  const folding = useFolding()
  const actions = useHubActions(overview.reload)
  const reviews = useReviews(overview.reload)
  const tab = tabOf(route)
  const opened = route.key
  const server = opened ? serverOf(opened) : null
  const roleSkill = opened ? roleSkillOf(opened) : null
  const [usage, setUsage] = React.useState(USAGE_VIEW)
  // 상세에서 돌아오면 보던 자리가 남고, 탭을 눌러 오면 맨 위부터 보이게 사용 기록 탭은 누를 때만 새로 그린다
  const [visit, setVisit] = React.useState(0)
  const onUsage = tab === 'usage' && !opened

  const providers = React.useMemo(() => providerMap(data?.providers), [data?.providers])
  const lines = React.useMemo(() => mergeSkills(data?.skills ?? [], providers), [data?.skills, providers])
  const kept = [...(data?.library ?? []), ...(data?.dirs ?? []).flatMap((d) => d.skills)]
  /** 역할에 가져와 넣을 수 있는 스킬: 폴더가 있는 것 */
  const toBring: KeptSkill[] = [
    ...(data?.library ?? []).map((s) => ({ key: s.key, name: s.name, description: s.description, place: t('skillhub.tab_library') })),
    ...(data?.dirs ?? []).flatMap((d) => d.skills.map((s) => ({ key: s.key, name: s.name, description: s.description, place: d.shown }))),
    ...lines.flatMap(({ skill: s }) => {
      const from = sourceLabel(s.source, s.origin)
      return s.path ? [{ key: s.key, name: s.name, description: s.description, place: t(from.key, { name: from.name }) }] : []
    }),
  ]
  const open = (key: string) => go(hubRoute('skills', key))
  const rescan = async () => {
    const scan = await act('skillhub.rescan', {})
    if (scan) overview.set((d) => d && { ...d, scan })
  }
  const toTab = (v: string) => {
    setVisit(visit + 1)
    go(hubRoute(v === 'usage' ? 'usage' : 'skills'))
  }

  return (
    <Tabs value={tab} onValueChange={toTab} className="flex min-h-0 flex-1 flex-col">
      <div hidden={!!opened} className={cn(FRAME, 'shrink-0 pt-8')}>
        <div className="flex flex-wrap items-start gap-x-4 gap-y-2">
          <div className="flex min-w-60 flex-1 flex-col gap-1">
            <h1 className="text-title font-semibold text-ink">{t('settings.menu.skills')}</h1>
            <p className="text-sub text-ink2">{t('settings.menu_desc.skills')}</p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <ScanStatus scan={data?.scan} />
            <Button disabled={!!data?.scan.running} onClick={() => void rescan()} data-testid="skills-rescan">
              <RefreshCw className={cn(data?.scan.running && 'animate-spin')} />
              {t('skillhub.read_again')}
            </Button>
            <Button onClick={() => go(CLI_SETUP)} data-testid="skills-setup">
              <SquareTerminal />
              {t('skillhub.setup_open')}
            </Button>
          </div>
        </div>
        <div className="mt-4 flex items-end gap-4 border-b border-line">
          <TabsList className="border-b-0" aria-label={t('settings.menu.skills')}>
            {TABS.map((id) => (
              <TabsTrigger key={id} value={id} data-testid={`skills-tab-${id}`}>
                {t(`skillhub.tab_${id}`)}
              </TabsTrigger>
            ))}
          </TabsList>
          {tab === 'skills' ? (
            <div className="mb-1.5 ml-auto w-60">
              <Input size="sm" icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('skillhub.search')} aria-label={t('skillhub.search')} data-testid="skills-search" />
            </div>
          ) : null}
        </div>
      </div>
      <div hidden={tab === 'usage' || !!opened} className="flex min-h-0 flex-1 flex-col">
        <ScrollArea className="flex-1">
          <div className={cn(FRAME, 'gap-8 pt-5 pb-8')}>
            {overview.error ? (
              <ErrorLine onRetry={overview.reload} retryLabel={t('common.retry')}>
                {overview.error}
              </ErrorLine>
            ) : null}
            <RolesLayer q={q} folding={folding} onOpen={open} kept={toBring} />
            <OwnLayer q={q} folding={folding} onSetup={() => go(CLI_SETUP)} />
            {data ? (
              <>
                <MineLayer library={data.library} dirs={data.dirs} providers={providers} actions={actions} q={q} folding={folding} onOpen={open} />
                <CliLayer data={data} lines={lines} providers={providers} q={q} folding={folding} onOpen={open} />
              </>
            ) : overview.error ? null : (
              <SkeletonList rows={6} />
            )}
          </div>
        </ScrollArea>
      </div>
      <div hidden={!onUsage} className="flex min-h-0 flex-1 flex-col">
        <UsageTab key={visit} view={usage} onView={setUsage} reading={!!data?.scan.running && !hasUsage(data)} active={onUsage} />
      </div>
      {roleSkill !== null ? (
        <RoleSkillDetail key={opened} name={roleSkill} />
      ) : server !== null ? (
        <McpDetail key={opened} mcpKey={server} tab={tab} providers={providers} active />
      ) : opened ? (
        <SkillDetail key={opened} skillKey={opened} tab={tab} line={lineWith(lines, opened)} saved={kept.find((l) => l.key === opened)} providers={providers} active actions={actions} reviews={reviews} />
      ) : null}
      {actions.dialog}
      {route.doc === CLI_SETUP.doc ? <SetupDialog onClose={() => replace(hubRoute('skills'))} /> : null}
    </Tabs>
  )
}

function ScanStatus({ scan }: { scan: HubScan | undefined }) {
  const t = useT()
  const text = !scan ? '' : scan.running ? t('skillhub.scan_running') : scan.scanned_at ? t('skillhub.scan_at', { when: ago(scan.scanned_at) }) : t('skillhub.scan_never')
  return (
    <span role="status" data-testid="skills-scan" className="text-meta whitespace-nowrap text-ink2">
      {text}
    </span>
  )
}
