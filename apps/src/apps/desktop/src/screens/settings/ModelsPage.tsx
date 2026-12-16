// 설정 → Coding Agent: 제공자별 계정 · 사용량 · 모델 목록 · 역할별 시스템 모델
import { Badge, Button, ErrorLine, ModelPicker, Progress, SkeletonList, Status, toast } from '@tting-os/ui'
import * as React from 'react'
import type { Provider, SystemModelRole } from '../../api-types'
import { ago, dayTime, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { providerName } from '../../parts/providers'
import { act, useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'

const ROLES: SystemModelRole[] = ['conversation', 'run', 'judge', 'batch']

export function ModelsPage() {
  const t = useT()
  const head = { title: t('settings.menu.models'), description: t('settings.menu_desc.models') }
  const q = useLatest('agents.overview', {}, { scopes: ['agents'] })
  if (q.error && !q.data)
    return (
      <SettingsPage {...head}>
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      </SettingsPage>
    )
  if (!q.data)
    return (
      <SettingsPage {...head}>
        <SkeletonList />
      </SettingsPage>
    )
  const d = q.data
  const setRole = async (role: SystemModelRole, model: string) => {
    if ((await act('agents.set_system_model', { role, model })) !== undefined) {
      toast(t('settings.system_model_saved', { role: t(`settings.role_${role}`), model: modelLabel(model) }), { level: 'ok' })
      q.reload()
    }
  }
  return (
    <SettingsPage {...head}>
      <SettingsSection title={t('settings.system_models')} description={t('settings.system_models_hint')}>
        {ROLES.map((r) => (
          <SettingsRow key={r} label={t(`settings.role_${r}`)} hint={t(`settings.role_hint_${r}`)}>
            <ModelPicker
              className="w-60"
              value={d.system_models[r]}
              onChange={(m) => void setRole(r, m)}
              models={modelOptions(withCurrent(d.chat_models, d.system_models[r]))}
              labels={pickerLabels(t('common.model'))}
              aria-label={t(`settings.role_${r}`)}
            />
          </SettingsRow>
        ))}
      </SettingsSection>

      {d.providers.map((p) => (
        <ProviderSection key={p.id} p={p} onSwitched={q.reload} />
      ))}
    </SettingsPage>
  )
}

function ProviderSection({ p, onSwitched }: { p: Provider; onSwitched: () => void }) {
  const t = useT()
  const [busy, setBusy] = React.useState<string | null>(null)
  const [reading, setReading] = React.useState(false)
  const [listing, setListing] = React.useState(false)
  const installed = p.installed !== false
  const readsUsage = installed && p.id !== 'grok'
  const readUsage = async () => {
    setReading(true)
    const r = await act('agents.refresh_usage', { provider: p.id })
    setReading(false)
    const failed = r?.refreshed[p.id]?.error
    if (failed) toast(t(failed === 'unreadable' ? 'settings.usage_unreadable' : 'settings.usage_read_failed'), { level: 'error' })
    else if (r !== undefined) onSwitched()
  }
  const readModels = async () => {
    setListing(true)
    const r = await act('agents.refresh_models', { provider: p.id })
    setListing(false)
    if (r?.errors[p.id]) toast(t('settings.models_read_failed', { name: providerName(p.id) }), { level: 'error' })
    if (r !== undefined) onSwitched()
  }
  const switchTo = async (account: string) => {
    setBusy(account)
    const r = await act('agents.switch', { provider: p.id, account })
    setBusy(null)
    if (r !== undefined) {
      toast(t('settings.account_switched', { name: account }), { level: 'ok' })
      onSwitched()
    }
  }
  return (
    <SettingsSection
      title={providerName(p.id)}
      description={installed ? t('settings.accounts_n', { n: p.accounts.length }) : undefined}
      actions={<Status tone={installed ? 'ok' : 'idle'} label={installed ? t('settings.cli_installed') : t('settings.cli_missing')} />}
    >
      {installed
        ? p.accounts.map((a) => {
            const primary = a.name === p.primary
            return (
              <SettingsRow
                key={a.name}
                data-provider={p.id}
                label={
                  <span className="flex items-center gap-2">
                    <span className="font-medium">{a.name}</span>
                    {primary ? <Badge tone="accent">{t('settings.primary')}</Badge> : null}
                  </span>
                }
                hint={[a.email, !primary && a.usage_cached_at ? t('settings.usage_cached', { when: ago(a.usage_cached_at) }) : null].filter(Boolean).join(' · ') || undefined}
              >
                {primary || p.id === 'grok' ? null : (
                  <Button size="sm" disabled={!!busy} onClick={() => void switchTo(a.name)}>
                    {t('settings.switch_account')}
                  </Button>
                )}
              </SettingsRow>
            )
          })
        : null}
      {readsUsage ? (
        <SettingsRow
          data-usage-row={p.id}
          label={t('settings.usage')}
          hint={p.usage_at ? t('settings.usage_cached', { when: ago(p.usage_at) }) : undefined}
          below={
            p.usage?.length ? (
              <div className="grid grid-cols-2 gap-x-6 gap-y-2.5">
                {p.usage.map((u) => {
                  const when = u.resets_at ? dayTime(u.resets_at) : u.resets
                  return <Progress key={u.label} value={u.percent} label={u.label} detail={`${Math.round(u.percent)}%${when ? ` · ${t('settings.resets_at', { when })}` : ''}`} />
                })}
              </div>
            ) : undefined
          }
        >
          <Button size="sm" disabled={reading} onClick={() => void readUsage()}>
            {t('settings.usage_refresh')}
          </Button>
        </SettingsRow>
      ) : null}
      {installed && (p.id === 'claude' || p.id === 'agy') ? (
        <SettingsRow
          data-models-row={p.id}
          label={t('settings.menu.models')}
          hint={p.models_at ? t('settings.models_read', { n: p.models?.length ?? 0, when: ago(p.models_at) }) : t('settings.models_unread')}
          below={
            p.models?.length ? (
              <div className="flex flex-wrap gap-1.5">
                {p.models.map((m) => (
                  <Badge key={m} tone="outline" size="md">
                    {modelLabel(m)}
                  </Badge>
                ))}
              </div>
            ) : undefined
          }
        >
          <Button size="sm" disabled={listing} onClick={() => void readModels()}>
            {t('settings.usage_refresh')}
          </Button>
        </SettingsRow>
      ) : null}
      {!installed || (!readsUsage && !p.accounts.length) ? <SettingsRow hint={installed ? '—' : t('settings.not_installed_cli')} /> : null}
    </SettingsSection>
  )
}
