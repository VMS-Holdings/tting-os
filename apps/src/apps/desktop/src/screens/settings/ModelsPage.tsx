// 설정 → Coding Agent: 제공자별 계정 · 사용량 · 모델 목록 · 역할별 시스템 모델
import { AlertDialog, Badge, Button, ErrorLine, IconButton, Progress, SkeletonList, Status, toast } from '@tting-task-manager/ui'
import { Trash2 } from 'lucide-react'
import * as React from 'react'
import type { AgentAccount, Provider, SystemModelRole } from '../../api-types'
import { ago, dayTime, useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { fromFields, joinModel, type ModelEffort, modelLabel, splitModel, toFields } from '../../parts/models'
import { providerName, usageLabel } from '../../parts/providers'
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
  const now: Record<SystemModelRole, ModelEffort> = {
    conversation: fromFields(d.areas.chat.model, d.areas.chat.effort),
    run: fromFields(d.areas.run.model, d.areas.run.effort),
    judge: splitModel(d.system_models.judge),
    batch: splitModel(d.system_models.batch),
  }
  const setRole = async (role: SystemModelRole, v: ModelEffort) => {
    if ((await act('agents.set_system_model', { role, ...toFields(v) })) !== undefined) {
      toast(t('settings.system_model_saved', { role: t(`settings.role_${role}`), model: modelLabel(joinModel(v)) }), { level: 'ok' })
      q.reload()
    }
  }
  return (
    <SettingsPage {...head}>
      <SettingsSection title={t('settings.system_models')} description={t('settings.system_models_hint')}>
        {ROLES.map((r) => (
          <SettingsRow key={r} label={t(`settings.role_${r}`)} hint={t(`settings.role_hint_${r}`)}>
            <ModelEffortPicker className="w-48" effortClassName="w-36" value={now[r]} onChange={(v) => void setRole(r, v)} catalog={d} aria-label={t(`settings.role_${r}`)} />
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
  const models = [...new Set(p.models?.map((m) => splitModel(m).model))]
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
  return (
    <SettingsSection
      title={providerName(p.id)}
      description={installed ? t('settings.accounts_n', { n: p.accounts.length }) : undefined}
      actions={<Status tone={installed ? 'ok' : 'idle'} label={installed ? t('settings.cli_installed') : t('settings.cli_missing')} />}
    >
      {installed ? <CliVersion p={p} onChanged={onSwitched} /> : null}
      {installed ? <Accounts p={p} onChanged={onSwitched} /> : null}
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
                  return <Progress key={u.label} value={u.percent} label={usageLabel(u.label)} detail={`${Math.round(u.percent)}%${when ? ` · ${t('settings.resets_at', { when })}` : ''}`} />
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
          hint={p.models_at ? t('settings.models_read', { n: models.length, when: ago(p.models_at) }) : t('settings.models_unread')}
          below={
            models.length ? (
              <div className="flex flex-wrap gap-1.5">
                {models.map((m) => (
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

/** 깔린 버전과 새 버전. 업데이트는 서버가 뒤에서 돌리고 끝나면 알림으로 알린다 */
function CliVersion({ p, onChanged }: { p: Provider; onChanged: () => void }) {
  const t = useT()
  const [checking, setChecking] = React.useState(false)
  const cli = p.cli
  const hint = cli?.updating
    ? t('settings.cli_updating')
    : !cli
      ? t('settings.cli_version_unknown')
      : !cli.version
        ? t('settings.cli_version_unread')
        : cli.behind && cli.latest
        ? t('settings.cli_version_behind', { version: cli.version, latest: cli.latest })
        : cli.latest
          ? t('settings.cli_version_current', { version: cli.version })
          : cli.version
  const update = async () => {
    if ((await act('agents.update_cli', { provider: p.id })) !== undefined) onChanged()
  }
  const check = async () => {
    setChecking(true)
    const r = await act('agents.check_cli_updates', { provider: p.id })
    setChecking(false)
    if (r === undefined) return
    const now = r.providers.find((x) => x.id === p.id)?.cli
    if (now?.latest && !now.behind) toast(t('settings.cli_no_update', { name: providerName(p.id) }), { level: 'ok' })
    onChanged()
  }
  return (
    <SettingsRow data-cli-version={p.id} data-behind={!!cli?.behind} label={t('settings.cli_version')} hint={hint}>
      {cli?.behind ? (
        <Button size="sm" variant="primary" disabled={cli.updating} onClick={() => void update()}>
          {t('settings.cli_update')}
        </Button>
      ) : (
        <Button size="sm" disabled={checking || !!cli?.updating} onClick={() => void check()}>
          {t('settings.cli_check')}
        </Button>
      )}
    </SettingsRow>
  )
}

/** 앱이 로그인을 보관한 계정: 더하기 · 전환 · 지우기 */
function Accounts({ p, onChanged }: { p: Provider; onChanged: () => void }) {
  const t = useT()
  const [busy, setBusy] = React.useState(false)
  const [removing, setRemoving] = React.useState<AgentAccount | null>(null)
  const name = providerName(p.id)
  const run = async (job: Promise<unknown>, done?: string) => {
    setBusy(true)
    const r = await job
    setBusy(false)
    if (r === undefined) return
    if (done) toast(done, { level: 'ok' })
    onChanged()
  }
  return (
    <>
      {p.accounts.map((a) => (
        <SettingsRow
          key={a.id}
          data-account={a.name}
          label={
            <span className="flex items-center gap-2">
              <span className="font-medium">{a.name}</span>
              {a.primary ? <Badge tone="accent">{t('settings.primary')}</Badge> : null}
            </span>
          }
          hint={[a.org, !a.primary && a.usage_cached_at ? t('settings.usage_cached', { when: ago(a.usage_cached_at) }) : null].filter(Boolean).join(' · ') || undefined}
        >
          {a.primary ? null : (
            <>
              <Button size="sm" disabled={busy || !!p.login_since} onClick={() => void run(act('agents.switch', { provider: p.id, account: a.id }), t('settings.account_switched', { name: a.name }))}>
                {t('settings.switch_account')}
              </Button>
              <IconButton label={t('settings.account_remove')} disabled={busy} onClick={() => setRemoving(a)}>
                <Trash2 />
              </IconButton>
            </>
          )}
        </SettingsRow>
      ))}
      {p.keyring ? <SettingsRow hint={t('settings.account_keyring')} /> : null}
      {!p.switchable ? null : p.login_since ? (
        <SettingsRow data-account-login={p.id} label={t('settings.account_login_waiting')} hint={t('settings.account_login_hint')}>
          <Button size="sm" onClick={() => void run(act('agents.cancel_login', { provider: p.id }))}>
            {t('common.cancel')}
          </Button>
        </SettingsRow>
      ) : (
        <SettingsRow data-account-login={p.id} hint={t('settings.account_add_hint', { name })}>
          <Button size="sm" disabled={busy} onClick={() => void run(act('agents.login', { provider: p.id }))}>
            {t('settings.account_add')}
          </Button>
        </SettingsRow>
      )}
      <AlertDialog
        open={!!removing}
        onOpenChange={(o) => !o && setRemoving(null)}
        title={t('settings.account_remove_title', { name: removing?.name ?? '' })}
        description={t('settings.account_remove_hint')}
        confirmLabel={t('settings.account_remove')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => removing && void run(act('agents.remove_account', { provider: p.id, account: removing.id }))}
      />
    </>
  )
}
