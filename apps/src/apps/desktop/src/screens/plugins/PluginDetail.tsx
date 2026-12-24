// 플러그인 상세. 설치 전: 내부 화면 → 좋은 점 → 사용 방법 → 작동 흐름 → 정보. 설치한 뒤: 온보딩(사용 방법) · 소개 · 변경 사항 · 설정 탭, 온보딩이 먼저다.
import { AlertDialog, Badge, Banner, Button, ErrorLine, KeyValue, ListRow, ScrollArea, SkeletonList, Switch, Tabs, TabsContent, TabsList, TabsTrigger } from '@tting-task-manager/ui'
import { BookOpen, PanelsTopLeft } from 'lucide-react'
import * as React from 'react'
import type { AboutCard, PluginAbout } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { BackTo, Flow, Gallery, GoodCards, HowSteps, type PictureCard, StoreSection } from '../../parts/store'
import { go, replace } from '../../shell/nav'
import { PermissionList, type usePluginActions } from './actions'
import type { Entry } from './model'
import { hasSettings, PluginSettings } from './PluginSettings'
import { PluginChanges, UpdateBanner } from './PluginUpdate'
import { InstallButton, McpCommands, PluginIcon, usePluginAbout } from './PluginsScreen'

type Actions = ReturnType<typeof usePluginActions>

const cards = (id: string, items: AboutCard[] | undefined): PictureCard[] => (items ?? []).map(({ image, title, body }) => ({ picture: { plugin: id, name: image }, title, body }))

const megabytes = (n: number | null | undefined) => (n ? `${(n / 1e6).toFixed(1)} MB` : null)

export function PluginDetail({ entry, tab, actions, repo, onSaved }: { entry: Entry; tab?: string; actions: Actions; repo?: string; onSaved: () => void }) {
  const t = useT()
  const p = entry.installed
  const about = usePluginAbout(entry)
  const steps = cards(entry.id, about.data?.steps)
  const waiting = about.loading && !about.data
  const openTab = (to: string) => replace({ screen: 'plugins', key: entry.id, tab: to })
  const tabs = [steps.length ? 'onboarding' : null, 'about', 'changes', p && hasSettings(p) ? 'settings' : null].filter(Boolean)
  const open = tab && tabs.includes(tab) ? tab : tabs[0]!
  return (
    <ScrollArea className="flex-1">
      <div className="mx-auto flex w-full max-w-page-wide flex-col gap-6 px-screen-x pt-4 pb-16">
        <BackTo label={t('plugins.title')} onClick={() => go({ screen: 'plugins' })} />
        <Head entry={entry} icon={about.data?.icon} actions={actions} />
        {p?.delisted ? <Banner tone="warn">{t(p.delisted === 'security' ? 'plugins.delisted_security' : 'plugins.delisted_note')}</Banner> : null}
        {p ? <UpdateBanner p={p} actions={actions} onChanges={open === 'changes' || p.broken ? undefined : () => openTab('changes')} /> : null}
        {p?.error ? <ErrorLine>{p.error}</ErrorLine> : null}
        {waiting ? (
          <SkeletonList rows={6} />
        ) : p && !p.broken ? (
          <Tabs value={open} onValueChange={openTab}>
            <TabsList>
              {steps.length ? <TabsTrigger value="onboarding">{t('plugins.onboarding')}</TabsTrigger> : null}
              <TabsTrigger value="about">{t('plugins.about')}</TabsTrigger>
              <TabsTrigger value="changes">{t('plugins.changes')}</TabsTrigger>
              {tabs.includes('settings') ? <TabsTrigger value="settings">{t('plugins.settings')}</TabsTrigger> : null}
            </TabsList>
            <TabsContent value="onboarding" className="pt-6" data-testid="plugin-onboarding">
              <HowSteps items={steps} />
            </TabsContent>
            <TabsContent value="about" className="pt-6">
              <About entry={entry} about={about.data} repo={repo} />
            </TabsContent>
            <TabsContent value="changes" className="pt-6" data-testid="plugin-changes">
              <PluginChanges id={entry.id} />
            </TabsContent>
            <TabsContent value="settings" className="pt-6" data-testid="plugin-settings">
              <PluginSettings p={p} onSaved={onSaved} />
            </TabsContent>
          </Tabs>
        ) : (
          <About entry={entry} about={about.data} steps={steps} repo={repo} />
        )}
      </div>
    </ScrollArea>
  )
}

function Head({ entry, icon, actions }: { entry: Entry; icon: string | undefined; actions: Actions }) {
  const t = useT()
  const p = entry.installed
  const [confirmRemove, setConfirmRemove] = React.useState(false)
  const latest = entry.catalog?.latest
  const busy = actions.busy === entry.id
  const facts = [p?.publisher ?? entry.catalog?.publisher, tKey(`plugins.category.${entry.category}`), p?.version ?? latest, p ? null : megabytes(entry.catalog?.size)].filter(Boolean)
  return (
    <div className="flex flex-wrap items-center gap-4">
      <PluginIcon name={icon} large />
      <div className="min-w-0 flex-1 basis-72">
        <h2 className="text-title font-semibold text-ink">{entry.name}</h2>
        <p className="mt-0.5 text-body text-ink2">{entry.description}</p>
        <p className="mt-1 text-meta text-ink2 tabular-nums">{facts.join(' · ')}</p>
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {p ? (
          <>
            {!p.dev ? (
              <Button variant="ghost" disabled={busy} onClick={() => setConfirmRemove(true)}>
                {t('plugins.remove')}
              </Button>
            ) : null}
            {p.enabled && p.ui ? (
              <Button variant="primary" onClick={() => go({ screen: 'plugin', key: entry.id })}>
                {t('plugins.open')}
              </Button>
            ) : null}
            <Switch checked={!!p.enabled} disabled={busy || p.dev} onCheckedChange={(on) => void actions.toggle(entry.id, on)} aria-label={t('plugins.enabled')} />
          </>
        ) : (
          <InstallButton variant="primary" entry={entry} actions={actions} label={t('plugins.install')} />
        )}
      </div>
      <AlertDialog
        open={confirmRemove}
        onOpenChange={setConfirmRemove}
        title={t('plugins.remove_title', { name: entry.name })}
        description={t('plugins.remove_description')}
        confirmLabel={t('plugins.remove')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void actions.remove(entry.id).then(() => go({ screen: 'plugins' }))}
      />
    </div>
  )
}

function About({ entry, about: a, steps = [], repo }: { entry: Entry; about: PluginAbout | null | undefined; steps?: PictureCard[]; repo?: string }) {
  const t = useT()
  const p = entry.installed
  return (
    <div className="flex flex-col gap-12">
      {a?.screens.length ? <Gallery items={cards(entry.id, a.screens)} label={t('plugins.sect_screens')} /> : null}
      {a?.good.length ? (
        <StoreSection title={t('plugins.sect_good')}>
          <GoodCards items={cards(entry.id, a.good)} />
        </StoreSection>
      ) : null}
      {steps.length ? (
        <StoreSection title={t('plugins.sect_steps')}>
          <HowSteps items={steps} />
        </StoreSection>
      ) : null}
      {a?.flow ? (
        <StoreSection title={t('plugins.sect_flow')}>
          <Flow {...a.flow} gives={t('plugins.flow_in')} where={t('plugins.flow_here')} />
        </StoreSection>
      ) : null}
      {p && !p.broken ? (
        <StoreSection title={t('plugins.sect_inside')}>
          <div className="divide-y divide-line rounded-lg border border-line">
            {p.menu ? <ListRow leading={<PanelsTopLeft className="size-4 text-ink2" />} title={p.menu.label} meta={<Badge>{t('plugins.kind_screen')}</Badge>} interactive={false} /> : null}
            {(p.skills ?? []).map((s) => (
              <ListRow key={s} leading={<BookOpen className="size-4 text-ink2" />} title={s} meta={<Badge>{t('plugins.kind_skill')}</Badge>} interactive={false} />
            ))}
          </div>
          {p.mcp ? <McpCommands commands={p.mcp.commands} /> : null}
        </StoreSection>
      ) : null}
      <StoreSection title={t('plugins.section_info')}>
        <KeyValue
          rows={[
            { k: t('plugins.info.publisher'), v: p?.publisher ?? entry.catalog?.publisher ?? '—' },
            { k: t('plugins.info.version'), v: p?.version ?? entry.catalog?.latest ?? '—' },
            { k: t('plugins.size'), v: megabytes(entry.catalog?.size) ?? '—' },
            { k: t('plugins.info.platforms'), v: (p?.platforms ?? entry.catalog?.platforms ?? []).join(' · ') || '—' },
            { k: t('plugins.info.permissions'), v: p ? <PermissionList permissions={p.permissions} requires={p.requires} /> : t('plugins.info.permissions_later') },
            { k: t('plugins.info.repository'), v: repo ?? '—' },
          ]}
        />
      </StoreSection>
    </div>
  )
}
