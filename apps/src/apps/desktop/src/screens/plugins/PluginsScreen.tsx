// 플러그인 화면 (04 §1-1, Paradev Plugins 화면): 플러그인 · 스킬 전환, 묶음별 두 열 격자, 칸을 누르면 상세(route.key).
import {
  AlertDialog,
  Badge,
  Banner,
  Button,
  CopyBlock,
  EmptyState,
  ErrorLine,
  IconButton,
  Input,
  KeyValue,
  ListRow,
  ScrollArea,
  Section,
  SkeletonList,
  Switch,
  Tabs,
  TabsList,
  TabsTrigger,
  cn,
} from '@tting-os/ui'
import { ArrowLeft, BookOpen, Puzzle, RefreshCw, Search } from 'lucide-react'
import * as React from 'react'
import { call } from '../../api'
import type { McpClient, PluginItem } from '../../api-types'
import { useT } from '../../i18n'
import { copyText } from '../../shell/clipboard'
import { useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { PermissionList, usePluginActions } from './actions'
import { type Entry, mergeEntries } from './model'

const CATEGORIES = ['builtin', 'productivity', 'communication', 'developer', 'other'] as const
const CLIENTS: McpClient[] = ['claude', 'codex', 'gemini', 'generic']

export function usePluginData(active: boolean) {
  const list = useLatest('plugins.list', {}, { active, scopes: ['plugins'] })
  const catalog = useLatest('plugins.catalog', {}, { active, scopes: ['plugins'] })
  const reload = () => {
    list.reload()
    catalog.reload()
  }
  return { list, catalog, reload }
}

export default function PluginsScreen({ route, active }: ScreenProps) {
  const t = useT()
  const { list, catalog, reload } = usePluginData(active)
  const actions = usePluginActions(reload)
  const [tab, setTab] = React.useState<'plugins' | 'skills'>('plugins')
  const [q, setQ] = React.useState('')
  const [refreshing, setRefreshing] = React.useState(false)
  const entries = mergeEntries(list.data?.items ?? [], catalog.data)

  const refresh = async () => {
    setRefreshing(true)
    try {
      catalog.set(await call('plugins.catalog', { refresh: true }))
      list.reload()
    } finally {
      setRefreshing(false)
    }
  }

  const selected = route.key ? entries.find((e) => e.id === route.key) : undefined
  if (route.key && selected) {
    return (
      <>
        <PluginDetail entry={selected} actions={actions} repo={catalog.data?.registry.repo} />
        {actions.dialog}
      </>
    )
  }

  const needle = q.trim().toLowerCase()
  const shown = entries.filter((e) => !needle || `${e.name} ${e.description} ${e.id}`.toLowerCase().includes(needle))
  const reg = catalog.data?.registry
  return (
    <ScrollArea className="flex-1">
      <div className="mx-auto flex w-full max-w-page-wide flex-col gap-5 px-6 py-6">
        <Tabs value={tab} onValueChange={(v) => setTab(v as 'plugins' | 'skills')}>
          <TabsList variant="segment">
            <TabsTrigger value="plugins">{t('plugins.tab_plugins')}</TabsTrigger>
            <TabsTrigger value="skills">{t('plugins.tab_skills')}</TabsTrigger>
          </TabsList>
        </Tabs>
        <div className="flex items-end gap-3">
          <div className="min-w-0 flex-1">
            <h1 className="text-title font-semibold text-ink">{t(tab === 'plugins' ? 'plugins.title' : 'plugins.skills_title')}</h1>
            <p className="mt-0.5 text-sub text-ink2">{t(tab === 'plugins' ? 'plugins.description' : 'plugins.skills_description')}</p>
          </div>
          <IconButton label={t('plugins.refresh')} onClick={() => void refresh()} disabled={refreshing}>
            <RefreshCw className={cn(refreshing && 'animate-spin')} />
          </IconButton>
        </div>
        <Input icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('plugins.search')} aria-label={t('plugins.search')} />
        {list.data?.dev ? <Banner tone="warn">{t('plugins.dev_banner')}</Banner> : null}
        {reg?.stale ? <Banner tone="warn">{t('plugins.registry_stale')}</Banner> : null}
        {reg?.error ? (
          <ErrorLine onRetry={() => void refresh()} retryLabel={t('common.retry')}>
            {reg.error.key ? t(reg.error.key, reg.error.vars) : reg.error.message}
          </ErrorLine>
        ) : null}
        {list.error ? <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>{list.error}</ErrorLine> : null}
        {!list.data && list.loading ? <SkeletonList rows={4} /> : null}
        {tab === 'plugins' ? (
          <PluginGrid entries={shown} actions={actions} />
        ) : (
          <SkillList items={(list.data?.items ?? []).filter((p) => !needle || p.name.toLowerCase().includes(needle))} />
        )}
      </div>
      {actions.dialog}
    </ScrollArea>
  )
}

function PluginGrid({ entries, actions }: { entries: Entry[]; actions: ReturnType<typeof usePluginActions> }) {
  const t = useT()
  if (!entries.length) return <EmptyState icon={<Puzzle />} title={t('plugins.empty')} />
  return (
    <>
      {CATEGORIES.map((cat) => {
        const items = entries.filter((e) => (CATEGORIES as readonly string[]).includes(e.category) ? e.category === cat : cat === 'other')
        if (!items.length) return null
        return (
          <section key={cat} className="flex flex-col gap-2">
            <h2 className="text-heading font-semibold text-ink">{t(`plugins.category.${cat}`)}</h2>
            <div className="grid grid-cols-2 gap-2">
              {items.map((e) => (
                <PluginCard key={e.id} entry={e} actions={actions} />
              ))}
            </div>
          </section>
        )
      })}
    </>
  )
}

function KindBadges({ p }: { p?: PluginItem }) {
  const t = useT()
  if (!p) return null
  return (
    <>
      {p.mcp ? <Badge tone="outline">{t('plugins.kind_mcp')}</Badge> : null}
      {p.skills?.length ? <Badge tone="outline">{t('plugins.kind_skill')}</Badge> : null}
      {p.ui || p.builtin ? <Badge tone="outline">{t('plugins.kind_screen')}</Badge> : null}
    </>
  )
}

function PluginIcon() {
  return (
    <div aria-hidden className="flex size-9 shrink-0 items-center justify-center rounded-lg border border-line bg-muted [&_svg]:size-4 [&_svg]:stroke-ink2">
      <Puzzle />
    </div>
  )
}

function PluginCard({ entry, actions }: { entry: Entry; actions: ReturnType<typeof usePluginActions> }) {
  const t = useT()
  const p = entry.installed
  const open = () => go({ screen: 'plugins', key: entry.id })
  return (
    <div
      role="button"
      tabIndex={0}
      data-plugin={entry.id}
      onClick={open}
      onKeyDown={(e) => e.key === 'Enter' && open()}
      className="flex cursor-default items-center gap-3 rounded-lg border border-line bg-panel px-3 py-2.5 transition-colors hover:border-ring"
    >
      <PluginIcon />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="truncate text-body font-medium text-ink">{entry.name}</span>
          <KindBadges p={p} />
          {p?.delisted ? <Badge tone="warn">{t('plugins.delisted')}</Badge> : null}
        </div>
        <p className="truncate text-meta text-ink2">{entry.description}</p>
      </div>
      <div className="flex shrink-0 items-center gap-2" onClick={(e) => e.stopPropagation()}>
        {p?.builtin ? (
          <Badge tone="neutral">{t('plugins.builtin')}</Badge>
        ) : p ? (
          <Switch
            checked={!!p.enabled}
            disabled={actions.busy === entry.id || p.dev}
            onCheckedChange={(on) => void actions.toggle(entry.id, on)}
            aria-label={t('plugins.enabled')}
          />
        ) : (
          <Button size="sm" disabled={actions.busy === entry.id || !entry.catalog?.available} onClick={() => void actions.install(entry.id)}>
            {entry.catalog?.available ? t('plugins.install') : t('plugins.unavailable')}
          </Button>
        )}
      </div>
    </div>
  )
}

function PluginDetail({ entry, actions, repo }: { entry: Entry; actions: ReturnType<typeof usePluginActions>; repo?: string }) {
  const t = useT()
  const p = entry.installed
  const [confirmRemove, setConfirmRemove] = React.useState(false)
  const latest = entry.catalog?.latest
  const canUpdate = !!(p?.installed && !p.builtin && !p.dev && latest && p.version && latest !== p.version)
  const busy = actions.busy === entry.id
  const screens = p?.builtin ? (p.screens ?? []).map((s) => t(`shell.nav_${s}`)) : p?.menu ? [p.menu.label] : []
  return (
    <ScrollArea className="flex-1">
      <div className="mx-auto flex w-full max-w-page-wide flex-col gap-6 px-6 py-6">
        <div>
          <Button variant="ghost" size="sm" onClick={() => go({ screen: 'plugins' })}>
            <ArrowLeft />
            {t('plugins.title')}
          </Button>
        </div>
        <div className="flex items-start gap-4">
          <PluginIcon />
          <div className="min-w-0 flex-1">
            <h1 className="text-title font-semibold text-ink">{entry.name}</h1>
            <p className="mt-0.5 text-sub text-ink2">{entry.description}</p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {p?.builtin ? (
              <Badge tone="neutral">{t('plugins.builtin')}</Badge>
            ) : p ? (
              <>
                {canUpdate ? (
                  <Button size="sm" disabled={busy} onClick={() => void actions.update(entry.id)}>
                    {t('plugins.update_to', { version: latest ?? '' })}
                  </Button>
                ) : null}
                <Button size="sm" onClick={() => go({ screen: 'settings', tab: 'plugins' })}>
                  {t('plugins.settings')}
                </Button>
                <Switch
                  checked={!!p.enabled}
                  disabled={busy || p.dev}
                  onCheckedChange={(on) => void actions.toggle(entry.id, on)}
                  aria-label={t('plugins.enabled')}
                />
                {!p.dev ? (
                  <Button size="sm" variant="danger" disabled={busy} onClick={() => setConfirmRemove(true)}>
                    {t('plugins.remove')}
                  </Button>
                ) : null}
              </>
            ) : (
              <Button variant="primary" disabled={busy || !entry.catalog?.available} onClick={() => void actions.install(entry.id)}>
                {t('plugins.install_plus')}
              </Button>
            )}
          </div>
        </div>
        {p?.delisted ? <Banner tone="warn">{t(p.delisted === 'security' ? 'plugins.delisted_security' : 'plugins.delisted_note')}</Banner> : null}
        {p?.needs_consent ? (
          <Banner tone="warn">
            {t('plugins.needs_consent', { version: p.needs_consent })}{' '}
            <Button size="sm" variant="link" onClick={() => void actions.update(entry.id)}>
              {t('plugins.review_update')}
            </Button>
          </Banner>
        ) : null}
        {p?.error ? <ErrorLine>{p.error}</ErrorLine> : null}

        <Section title={t('plugins.section_screens')} count={screens.length}>
          {screens.length ? (
            <div className="divide-y divide-line rounded-lg border border-line">
              {screens.map((s, i) => (
                <ListRow
                  key={s}
                  title={s}
                  onClick={() =>
                    p?.builtin
                      ? go({ screen: (p.screens?.[i] ?? 'today') as 'today' })
                      : p?.enabled && p.ui
                        ? go({ screen: 'plugin', key: entry.id })
                        : undefined
                  }
                />
              ))}
            </div>
          ) : (
            <p className="text-sub text-ink2">{t('plugins.none')}</p>
          )}
        </Section>

        <Section title={t('plugins.section_skills')} count={p?.skills?.length ?? 0}>
          {p?.skills?.length ? (
            <div className="divide-y divide-line rounded-lg border border-line">
              {p.skills.map((s) => (
                <ListRow key={s} leading={<BookOpen className="size-4 text-ink2" />} title={s} interactive={false} />
              ))}
            </div>
          ) : (
            <p className="text-sub text-ink2">{t('plugins.none')}</p>
          )}
        </Section>

        <Section title={t('plugins.section_mcp')} count={p?.mcp ? 1 : 0}>
          {p?.mcp ? <McpCommands commands={p.mcp.commands} /> : <p className="text-sub text-ink2">{t('plugins.none')}</p>}
        </Section>

        <Section title={t('plugins.section_info')}>
          <KeyValue
            rows={[
              { k: t('plugins.info.publisher'), v: p?.publisher ?? entry.catalog?.publisher ?? '—' },
              { k: t('plugins.info.category'), v: t(`plugins.category.${entry.category}`) },
              { k: t('plugins.info.version'), v: p?.version ?? latest ?? '—' },
              { k: t('plugins.info.platforms'), v: (p?.platforms ?? entry.catalog?.platforms ?? []).join(' · ') || '—' },
              { k: t('plugins.info.permissions'), v: p ? <PermissionList permissions={p.permissions} requires={p.requires} /> : t('plugins.info.permissions_later') },
              { k: t('plugins.info.repository'), v: repo ?? '—' },
            ]}
          />
        </Section>
      </div>
      <AlertDialog
        open={confirmRemove}
        onOpenChange={setConfirmRemove}
        title={t('plugins.remove_title', { name: entry.name })}
        description={t('plugins.remove_description')}
        confirmLabel={t('plugins.remove')}
        cancelLabel={t('common.action.cancel')}
        danger
        onConfirm={() => void actions.remove(entry.id).then(() => go({ screen: 'plugins' }))}
      />
    </ScrollArea>
  )
}

export function McpCommands({ commands }: { commands: Record<McpClient, string> }) {
  const t = useT()
  const [client, setClient] = React.useState<McpClient>('claude')
  return (
    <div className="flex flex-col gap-2">
      <Tabs value={client} onValueChange={(v) => setClient(v as McpClient)}>
        <TabsList variant="segment">
          {CLIENTS.map((c) => (
            <TabsTrigger key={c} value={c}>
              {t(`plugins.client.${c}`)}
            </TabsTrigger>
          ))}
        </TabsList>
      </Tabs>
      <CopyBlock
        text={commands[client]}
        actions={
          <Button size="sm" variant="ghost" onClick={() => void copyText(commands[client])}>
            {t('common.copy')}
          </Button>
        }
      />
    </div>
  )
}

function SkillList({ items }: { items: PluginItem[] }) {
  const t = useT()
  const rows = items.flatMap((p) => (p.skills ?? []).map((s) => ({ skill: s, plugin: p })))
  if (!rows.length) return <EmptyState icon={<BookOpen />} title={t('plugins.skills_empty')} />
  return (
    <div className="divide-y divide-line rounded-lg border border-line bg-panel">
      {rows.map((r) => (
        <ListRow
          key={`${r.plugin.id}/${r.skill}`}
          leading={<BookOpen className="size-4 text-ink2" />}
          title={r.skill}
          subtitle={r.plugin.name}
          onClick={() => go({ screen: 'plugins', key: r.plugin.id })}
        />
      ))}
    </div>
  )
}
