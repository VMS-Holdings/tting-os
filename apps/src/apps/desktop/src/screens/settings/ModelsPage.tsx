// 설정 → Coding Agent: 제공자별 계정 · 사용량 · 대화 모델 · 역할별 시스템 모델
import { Badge, Button, Card, CardBody, CardHeader, ErrorLine, Field, ListRow, ModelPicker, Progress, SkeletonList, Status, toast } from '@tting-os/ui'
import * as React from 'react'
import type { Provider, SystemModelRole } from '../../api-types'
import { ago, hhmm, type MsgKey, shortDate, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { act, useLatest } from '../../shell/data'
import { SettingsPage } from './parts'

const ROLES: SystemModelRole[] = ['conversation', 'run', 'judge', 'batch']
const NAMES: Record<string, string> = { claude: 'Claude Code', agy: 'Antigravity', codex: 'ChatGPT · Codex', grok: 'Grok' }

const resetsAt = (iso: string) => {
  const d = new Date(iso)
  return d.toDateString() === new Date().toDateString() ? hhmm(iso) : `${shortDate(iso)} ${hhmm(iso)}`
}

export function ModelsPage() {
  const t = useT()
  const head = { title: t('settings.menu.models'), description: t('settings.menu_desc.models') }
  const q = useLatest('agents.overview', {}, { scopes: ['agents'] })
  if (q.error && !q.data)
    return (
      <SettingsPage {...head}>
        <ErrorLine onRetry={q.reload}>{q.error}</ErrorLine>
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
      toast(t('settings.system_model_saved', { role: t(`settings.role_${role}` as MsgKey), model: modelLabel(model) }), { level: 'ok' })
      q.reload()
    }
  }
  return (
    <SettingsPage {...head}>
      <div className="flex flex-col gap-4">
        <Card>
          <CardHeader title={t('settings.system_models')} description={t('settings.system_models_hint')} />
          <CardBody className="flex flex-col divide-y divide-line">
            {ROLES.map((r) => (
              <Field key={r} inline label={t(`settings.role_${r}` as MsgKey)} hint={t(`settings.role_hint_${r}` as MsgKey)}>
                <ModelPicker
                  className="w-60"
                  value={d.system_models[r]}
                  onChange={(m) => void setRole(r, m)}
                  models={modelOptions(withCurrent(d.chat_models, d.system_models[r]))}
                  labels={pickerLabels(t('common.model'))}
                  aria-label={t(`settings.role_${r}` as MsgKey)}
                />
              </Field>
            ))}
          </CardBody>
        </Card>

        {d.providers.map((p) => (
          <ProviderCard key={p.id} p={p} onSwitched={q.reload} />
        ))}

        <Card>
          <CardHeader title={t('settings.chat_models')} description={t('settings.chat_models_hint')} />
          <CardBody className="flex flex-wrap gap-1.5">
            {d.chat_models.map((m) => (
              <Badge key={m} tone="outline" size="md">
                {modelLabel(m)}
                <span className="font-mono text-min text-ink2">{m.startsWith('agy:') ? 'agy' : 'claude'}</span>
              </Badge>
            ))}
          </CardBody>
        </Card>
      </div>
    </SettingsPage>
  )
}

function ProviderCard({ p, onSwitched }: { p: Provider; onSwitched: () => void }) {
  const t = useT()
  const [busy, setBusy] = React.useState<string | null>(null)
  const installed = p.installed !== false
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
    <Card data-provider={p.id}>
      <CardHeader
        title={NAMES[p.id] ?? p.id}
        description={installed ? t('settings.accounts_n', { n: p.accounts.length }) : t('settings.not_installed_cli')}
        actions={<Status tone={installed ? 'ok' : 'idle'} label={installed ? t('settings.cli_installed') : t('settings.cli_missing')} />}
      />
      {installed && (p.accounts.length || p.usage?.length) ? (
        <CardBody className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-6">
          <div className="flex min-w-0 flex-col">
            <div className="pb-1 text-meta font-semibold text-ink2">{t('settings.accounts')}</div>
            {p.accounts.map((a) => {
              const primary = a.name === p.primary
              return (
                <ListRow
                  key={a.name}
                  interactive={false}
                  className="px-0"
                  title={
                    <span className="flex items-center gap-2">
                      <span className="font-medium">{a.name}</span>
                      {primary ? <Badge tone="accent">{t('settings.primary')}</Badge> : null}
                    </span>
                  }
                  subtitle={[a.email, !primary && a.usage_cached_at ? t('settings.usage_cached', { when: ago(a.usage_cached_at) }) : null].filter(Boolean).join(' · ')}
                  actions={
                    primary || p.id === 'grok' ? null : (
                      <Button size="sm" disabled={!!busy} onClick={() => void switchTo(a.name)}>
                        {t('settings.switch_account')}
                      </Button>
                    )
                  }
                />
              )
            })}
          </div>
          <div className="flex min-w-0 flex-col gap-2.5">
            <div className="text-meta font-semibold text-ink2">{t('settings.usage')}</div>
            {p.usage?.length ? (
              p.usage.map((u) => (
                <Progress
                  key={u.label}
                  value={u.percent}
                  label={u.label}
                  detail={`${Math.round(u.percent)}%${u.resets_at ? ` · ${t('settings.resets_at', { when: resetsAt(u.resets_at) })}` : ''}`}
                />
              ))
            ) : (
              <p className="text-meta text-ink2">—</p>
            )}
          </div>
        </CardBody>
      ) : null}
    </Card>
  )
}
