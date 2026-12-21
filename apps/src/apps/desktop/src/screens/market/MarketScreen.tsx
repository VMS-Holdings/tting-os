// Marketplace: 홈 · 검색 · 상세 · 내 상품. 상품 이름 · 설명은 tting 이 준 언어 그대로, 고정 문구만 t(). tting 에서 실행하기는 머리의 「실행 설정」에서 켜고 끈다.
import {
  Badge,
  Banner,
  Button,
  EmptyState,
  ErrorLine,
  FilterChip,
  IconButton,
  Input,
  ListRow,
  Popover,
  PopoverContent,
  PopoverTrigger,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  Switch,
  cn,
  toast,
} from '@tting-task-manager/ui'
import { LogOut, PackageOpen, Search, SlidersHorizontal, Store } from 'lucide-react'
import * as React from 'react'
import { HEAD_LABEL_BUSY, Screen } from '../../parts/screen'
import { revealPath } from '../../api'
import type { MarketQuery, MarketRun, SkuCard, SkuKind } from '../../api-types'
import { ago, useT } from '../../i18n'
import { TtingSignIn } from '../../parts/login-wait'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { SkuTile } from './sku'
import { MarketDetail } from './MarketDetail'
import { PluginSections } from '../plugins/sections'
import { SettingsRow } from '../settings/parts'
import { useSetter, useSettings } from '../settings/useSettings'

type Tab = 'home' | 'search' | 'mine'
const TABS: Tab[] = ['home', 'search', 'mine']
const SCOPES = ['market', 'tting', 'accounts']

export default function MarketScreen({ route, active }: ScreenProps) {
  const t = useT()
  const tab: Tab = TABS.includes(route.tab as Tab) ? (route.tab as Tab) : 'home'
  const status = useLatest('tting.status', {}, { active, scopes: ['tting', 'accounts'] })
  const signedIn = status.data?.signed_in ?? false

  return (
    <Screen
      title={t('market.title')}
      description={t('market.description')}
      actions={
        <>
          {signedIn ? (
            <>
              <Badge tone="outline" className="hidden @7xl/head:inline-flex group-data-[tight]/head:hidden">
                {t('market.signed_in_as', { who: status.data?.identity ?? 'tting' })}
              </Badge>
              <Button variant="ghost" aria-label={t('market.sign_out')} onClick={() => void act('tting.sign_out', {})}>
                <LogOut />
                <span className={HEAD_LABEL_BUSY}>{t('market.sign_out')}</span>
              </Button>
            </>
          ) : (
            <TtingSignIn login={status.data?.login} labelClassName={HEAD_LABEL_BUSY} />
          )}
          <RunSettings />
          <PluginSections at="market" />
        </>
      }
      lead={
        route.key ? undefined : (
          <Segmented
            aria-label={t('market.title')}
            value={tab}
            onChange={(v) => go({ screen: 'market', tab: v })}
            options={TABS.map((v) => ({ value: v, label: t(`market.tab.${v}`) }))}
          />
        )
      }
    >
      {status.data?.state === 'needs_reauth' ? (
        <Banner tone="warn" className="m-2">
          {t('market.needs_reauth')}
        </Banner>
      ) : null}
      <ScrollArea className="flex-1">
        {route.key ? (
          <MarketDetail skuId={route.key} active={active} login={status.data?.login} />
        ) : tab === 'home' ? (
          <Home active={active} />
        ) : tab === 'search' ? (
          <SearchTab active={active} initialCategory={route.ref} />
        ) : (
          <Mine active={active} />
        )}
      </ScrollArea>
    </Screen>
  )
}

/** tting 에서 실행하기를 켜고 끈다 (설정의 마켓플레이스 메뉴에 있던 것) */
function RunSettings() {
  const t = useT()
  const { data, busy, set } = useSetter()
  if (!data) return null
  return (
    <Popover>
      <PopoverTrigger asChild>
        <IconButton label={t('market.run_settings')} data-testid="market-run-settings">
          <SlidersHorizontal />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-popover p-0">
        <SettingsRow htmlFor="cloud-runs" label={t('market.cloud_runs')} hint={t('market.cloud_runs_hint')}>
          <Switch id="cloud-runs" checked={data.tting.cloud_runs} disabled={busy} onCheckedChange={(v) => void set('tting.cloud_runs', v)} />
        </SettingsRow>
      </PopoverContent>
    </Popover>
  )
}

function Grid({ items, large }: { items: SkuCard[]; large?: boolean }) {
  return (
    <div className={cn('grid grid-cols-2 gap-4', large ? 'xl:grid-cols-3' : 'lg:grid-cols-3 xl:grid-cols-4')}>
      {items.map((c) => (
        <SkuTile key={c.skuId} c={c} large={large} />
      ))}
    </div>
  )
}

function Offline({ on }: { on: boolean | undefined }) {
  const t = useT()
  return on ? (
    <Banner tone="warn" className="mb-4">
      {t('market.offline')}
    </Banner>
  ) : null
}

function Home({ active }: { active: boolean }) {
  const t = useT()
  const home = useLatest('market.home', {}, { active, scopes: SCOPES })
  if (home.error)
    return (
      <ErrorLine className="px-screen-x py-4" onRetry={home.reload} retryLabel={t('common.retry')}>
        {home.error}
      </ErrorLine>
    )
  if (!home.data) return <SkeletonList rows={6} className="px-screen-x py-4" />
  return (
    <div className="mx-auto flex w-full max-w-page-full flex-col gap-8 px-screen-x py-4">
      <Offline on={home.data.offline} />
      {home.data.categories.length ? (
        <div className="flex flex-wrap gap-1.5">
          {home.data.categories.map((c) => (
            <FilterChip key={c.key} onClick={() => go({ screen: 'market', tab: 'search', ref: c.key })}>
              {c.name}
            </FilterChip>
          ))}
        </div>
      ) : null}
      {home.data.sections.map((s) => (
        <Section key={s.key} title={t(`market.section.${s.key}`)} count={s.items.length} bodyClassName="pt-1">
          <Grid items={s.items} large={s.key === 'featured'} />
        </Section>
      ))}
      {home.data.sections.length === 0 ? <EmptyState icon={<Store />} title={t('market.empty')} /> : null}
    </div>
  )
}

function SearchTab({ active, initialCategory }: { active: boolean; initialCategory?: string }) {
  const t = useT()
  const [text, setText] = React.useState('')
  const [q, setQ] = React.useState<MarketQuery>({ category: initialCategory })
  const [more, setMore] = React.useState<SkuCard[]>([])
  const [cursor, setCursor] = React.useState<string | null>(null)
  const res = useLatest('market.search', q, { active, scopes: SCOPES })
  React.useEffect(() => {
    setMore([])
    setCursor(res.data?.next_cursor ?? null)
  }, [res.data])
  const kinds: ('ALL' | SkuKind)[] = ['ALL', 'WORKFLOW', 'AGENT', 'SKILL']

  const loadMore = async () => {
    if (!cursor) return
    const r = await act('market.search', { ...q, cursor })
    if (!r) return
    setMore((m) => [...m, ...r.items])
    setCursor(r.next_cursor)
  }

  return (
    <div className="mx-auto flex w-full max-w-page-full flex-col gap-4 px-screen-x py-4">
      <form
        className="flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault()
          setQ((x) => ({ ...x, q: text.trim() || undefined }))
        }}
      >
        <Input
          className="min-w-0 flex-1"
          icon={<Search />}
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder={t('market.search_placeholder')}
          aria-label={t('market.search_placeholder')}
        />
        <Segmented
          aria-label={t('market.kind_label')}
          value={q.kind ?? 'ALL'}
          onChange={(v) => setQ((x) => ({ ...x, kind: v === 'ALL' ? undefined : v }))}
          options={kinds.map((k) => ({ value: k, label: t(`market.kind.${k}`) }))}
        />
        <Segmented
          aria-label={t('market.sort_label')}
          value={q.sort ?? 'LATEST'}
          onChange={(v) => setQ((x) => ({ ...x, sort: v }))}
          options={(['LATEST', 'POPULAR'] as const).map((s) => ({ value: s, label: t(`market.sort.${s}`) }))}
        />
      </form>
      {res.data?.categories.length ? (
        <div className="flex flex-wrap gap-1.5">
          {res.data.categories.map((c) => (
            <FilterChip key={c} active={q.category === c} onClick={() => setQ((x) => ({ ...x, category: x.category === c ? undefined : c }))}>
              {c}
            </FilterChip>
          ))}
        </div>
      ) : null}
      <Offline on={res.data?.offline} />
      {res.error ? <ErrorLine onRetry={res.reload} retryLabel={t('common.retry')}>{res.error}</ErrorLine> : null}
      {!res.data ? (
        <SkeletonList rows={4} />
      ) : res.data.items.length + more.length === 0 ? (
        <EmptyState icon={<Search />} title={t('market.no_results')} />
      ) : (
        <Grid items={[...res.data.items, ...more]} />
      )}
      {cursor ? (
        <Button variant="secondary" onClick={() => void loadMore()}>
          {t('market.load_more')}
        </Button>
      ) : null}
    </div>
  )
}

function Mine({ active }: { active: boolean }) {
  const t = useT()
  const runs = useLatest('market.runs', {}, { active, scopes: SCOPES })
  const settings = useSettings()
  const home = settings.data?.paths.home

  const open = async (r: MarketRun) => {
    const first = r.artifact_refs[0]
    if (!home || !first || !(await revealPath(`${home}/${first}`))) toast(first ?? r.name, { level: 'info' })
  }

  return (
    <div className="flex flex-col gap-6 px-screen-x py-4">
      <Section title={t('market.mine.runs')} count={runs.data?.items.length}>
        {runs.error ? <ErrorLine onRetry={runs.reload} retryLabel={t('common.retry')}>{runs.error}</ErrorLine> : null}
        {runs.data?.items.length === 0 ? <EmptyState compact icon={<PackageOpen />} title={t('market.mine.no_runs')} /> : null}
        {runs.data?.items.map((r) => (
          <ListRow
            key={r.id}
            title={r.name}
            subtitle={r.error ?? ago(r.finished_at ?? r.created_at)}
            meta={
              <>
                {r.points !== null ? <Badge tone="outline">{t('market.points', { points: r.points })}</Badge> : null}
                <Badge tone={r.state === 'failed' ? 'danger' : 'neutral'}>{t(`market.run_state.${r.state}`)}</Badge>
              </>
            }
            onClick={r.artifact_refs.length ? () => void open(r) : undefined}
          />
        ))}
      </Section>
    </div>
  )
}
