// Marketplace: 홈 · 검색 · 상세 · 내 상품. 상품 이름 · 설명은 tting 이 준 언어 그대로, 고정 문구만 t(). tting 에서 실행하기는 머리의 「실행 설정」에서 켜고 끈다.
import {
  AlertDialog,
  Avatar,
  Badge,
  Banner,
  Button,
  Card,
  Dialog,
  DialogContent,
  EmptyState,
  ErrorLine,
  FilterChip,
  IconButton,
  Input,
  ListRow,
  Markdown,
  Popover,
  PopoverContent,
  PopoverTrigger,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  Switch,
  toast,
} from '@tting-os/ui'
import { ArrowLeft, LogOut, PackageOpen, Search, SlidersHorizontal, Store } from 'lucide-react'
import * as React from 'react'
import { HEAD_LABEL_BUSY, Screen } from '../../parts/screen'
import { fixtureMode, openUrl, revealPath } from '../../api'
import type { MarketDetail, MarketQuery, MarketRun, SkuCard, SkuKind } from '../../api-types'
import { ago, getLang, tKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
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

  const signIn = async () => {
    const o = await act('tting.sign_in', {})
    if (o?.kind === 'browser') {
      if (!fixtureMode) await openUrl(o.url)
      toast(t('market.sign_in_continue'), { level: 'info' })
    }
  }

  return (
    <Screen
      head="search"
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
            <Button onClick={() => void signIn()}>
              {t('market.sign_in')}
            </Button>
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
          <Detail skuId={route.key} active={active} onSignIn={() => void signIn()} />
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

function price(c: SkuCard): string | null {
  const minor = c.promotion ? c.promotion.priceMinor : c.priceMinor
  if (minor === null) return null
  return new Intl.NumberFormat(getLang(), { style: 'currency', currency: 'USD' }).format(minor / 100)
}

function SkuBadges({ c }: { c: SkuCard }) {
  const t = useT()
  const p = price(c)
  return (
    <div className="flex flex-wrap items-center gap-1">
      <Badge tone="neutral">{t(`market.kind.${c.skuKind}`)}</Badge>
      {c.publisher.official ? <Badge tone="neutral">{t('market.badge.official')}</Badge> : null}
      {c.saleMode === 'RUN_PACK' ? <Badge tone="outline">{t('market.badge.once')}</Badge> : null}
      {c.machineTranslated ? <Badge tone="outline">{t('market.badge.translated')}</Badge> : null}
      <Badge tone="outline">{p ?? t('market.free')}</Badge>
    </div>
  )
}

function SkuTile({ c }: { c: SkuCard }) {
  return (
    <Card interactive className="flex cursor-default flex-col gap-2 p-3" onClick={() => go({ screen: 'market', key: c.skuId })}>
      <div className="flex min-w-0 items-center gap-2">
        <Avatar name={c.name} />
        <div className="min-w-0 flex-1">
          <div className="truncate text-body font-medium text-ink">{c.name}</div>
          <div className="truncate text-meta text-ink2">{c.publisher.displayName ?? ''}</div>
        </div>
      </div>
      {c.summary ? <p className="line-clamp-2 text-sub text-ink2">{c.summary}</p> : null}
      <SkuBadges c={c} />
    </Card>
  )
}

function Grid({ items }: { items: SkuCard[] }) {
  return (
    <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
      {items.map((c) => (
        <SkuTile key={c.skuId} c={c} />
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
    <div className="flex flex-col gap-6 px-screen-x py-4">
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
        <Section key={s.key} title={t(`market.section.${s.key}`)} count={s.items.length}>
          <Grid items={s.items} />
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
    <div className="flex flex-col gap-4 px-screen-x py-4">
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

function Detail({ skuId, active, onSignIn }: { skuId: string; active: boolean; onSignIn: () => void }) {
  const t = useT()
  const d = useLatest('market.detail', { sku_id: skuId }, { active, scopes: [...SCOPES, 'settings'] })
  const turning = useSetter()
  const [confirm, setConfirm] = React.useState(false)
  const [choices, setChoices] = React.useState<{ workflow_id: string; name: string }[] | null>(null)
  const [busy, setBusy] = React.useState(false)

  const run = async (workflow_id?: string) => {
    setBusy(true)
    const r = await act('market.run', workflow_id ? { sku_id: skuId, workflow_id, confirm: true } : { sku_id: skuId, confirm: true })
    setBusy(false)
    if (!r) return
    if (r.kind === 'started') toast(t('market.run_started'), { level: 'ok', onClick: () => go({ screen: 'market', tab: 'mine' }) })
    else if (r.kind === 'choose') setChoices(r.choices)
    else {
      toast(t('market.not_owned'), { level: 'warn' })
      void openUrl(r.web_url)
    }
  }

  if (d.error)
    return (
      <div className="px-screen-x py-4">
        <BackLink />
        <ErrorLine onRetry={d.reload} retryLabel={t('common.retry')}>
          {d.error}
        </ErrorLine>
      </div>
    )
  if (!d.data) return <SkeletonList rows={6} className="px-screen-x py-4" />
  const x: MarketDetail = d.data
  const s = x.sku
  const online = !x.offline
  const estimate = s.runEstimate?.blockingPoints ?? null

  return (
    <div className="mx-auto flex w-full max-w-page-form flex-col gap-5 px-screen-x py-4">
      <BackLink />
      <Offline on={x.offline} />
      <div className="flex items-start gap-3">
        <Avatar name={s.name} />
        <div className="min-w-0 flex-1">
          <h2 className="text-title font-semibold text-ink">{s.name}</h2>
          <p className="text-sub text-ink2">{s.publisher.displayName ?? ''}</p>
          <div className="mt-2">
            <SkuBadges c={s} />
          </div>
        </div>
      </div>
      <div className="flex flex-wrap gap-2">
        {!x.signed_in ? (
          <Button variant="primary" onClick={onSignIn}>
            {t('market.sign_in')}
          </Button>
        ) : null}
        {x.signed_in && x.cloud_runnable ? (
          <Button variant="primary" disabled={!online || !x.cloud_runs || busy} onClick={() => setConfirm(true)}>
            {t(`market.run_${x.run_kind}`)}
          </Button>
        ) : null}
        <Button variant="ghost" onClick={() => void openUrl(x.web_url)}>
          {t('market.open_in_tting')}
        </Button>
      </div>
      {x.signed_in && x.cloud_runnable && !x.cloud_runs ? (
        <p className="flex flex-wrap items-center gap-2 text-meta text-ink2">
          {t('market.cloud_runs_off')}
          <Button size="sm" disabled={turning.busy} onClick={() => void turning.set('tting.cloud_runs', true).then((r) => r && d.reload())} data-testid="cloud-runs-on">
            {t('market.cloud_runs_turn_on')}
          </Button>
        </p>
      ) : null}
      {s.description ? <Markdown onLink={(h) => void openUrl(h)}>{s.description}</Markdown> : <p className="text-sub text-ink2">{s.summary}</p>}
      <Section title={t('market.requirements')} count={x.requirements.length}>
        {x.requirements.map((r, i) => (
          <ListRow
            key={i}
            title={r.nameHint}
            subtitle={r.description ?? undefined}
            meta={
              <>
                <Badge tone="neutral">{tKey(`market.req.${r.refKind}`)}</Badge>
                {r.required ? null : <Badge tone="outline">{t('market.optional')}</Badge>}
              </>
            }
          />
        ))}
      </Section>
      <AlertDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={t('market.confirm_title', { name: s.name })}
        description={estimate === null ? t('market.confirm_body') : t('market.confirm_body_points', { points: estimate })}
        confirmLabel={t('market.confirm_run')}
        cancelLabel={t('common.cancel')}
        onConfirm={() => void run()}
      />
      {choices ? (
        <Dialog open onOpenChange={(o) => !o && setChoices(null)}>
          <DialogContent title={t('market.choose_title')} description={t('market.choose_body')} closeLabel={t('common.close')} width="sm">
            <div className="flex flex-col">
              {choices.map((c) => (
                <ListRow
                  key={c.workflow_id}
                  title={c.name}
                  subtitle={c.workflow_id}
                  onClick={() => {
                    setChoices(null)
                    void run(c.workflow_id)
                  }}
                />
              ))}
            </div>
          </DialogContent>
        </Dialog>
      ) : null}
    </div>
  )
}

function BackLink() {
  const t = useT()
  return (
    <div>
      <Button size="sm" variant="ghost" onClick={() => go({ screen: 'market' })}>
        <ArrowLeft />
        {t('market.back')}
      </Button>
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
