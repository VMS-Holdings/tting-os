// 설정 → 실험 & 테스트: tting 서버 주소가 살아 있는지 본다. 주소도 여기서 바꾼다.
import { Button, Input, Status } from '@tting-os/ui'
import { RefreshCw } from 'lucide-react'
import * as React from 'react'
import type { TtingHealth } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const SERVICES = [
  { id: 'api', setting: 'tting.api_url' },
  { id: 'mcp', setting: 'tting.mcp_url' },
] as const

export function LabPage() {
  const t = useT()
  const check = useLatest('tting.check', {}, { scopes: ['settings'] })
  const { data, busy, set } = useSetter()
  return (
    <SettingsPage title={t('settings.menu.lab')} description={t('settings.menu_desc.lab')}>
      <SettingsSection
        title={t('settings.lab.status')}
        actions={
          <Button size="sm" variant="ghost" disabled={check.loading} onClick={check.reload}>
            <RefreshCw className={check.loading ? 'animate-spin' : undefined} />
            {t('settings.connections.recheck')}
          </Button>
        }
      >
        {SERVICES.map((s) => (
          <ServiceRow
            key={s.id}
            id={s.id}
            health={check.loading ? undefined : check.data?.items.find((h) => h.id === s.id)}
            error={check.loading ? null : check.error}
            url={data?.tting[`${s.id}_url`] ?? ''}
            busy={busy}
            onSave={(url) => set(s.setting, url)}
          />
        ))}
      </SettingsSection>
    </SettingsPage>
  )
}

function ServiceRow({ id, health, error, url, busy, onSave }: { id: TtingHealth['id']; health: TtingHealth | undefined; error: string | null | undefined; url: string; busy: boolean; onSave: (url: string) => Promise<unknown> }) {
  const t = useT()
  const [draft, setDraft] = React.useState<string | null>(null)
  const save = async (e: React.FormEvent) => {
    e.preventDefault()
    if (draft !== null && (await onSave(draft.trim()))) setDraft(null)
  }
  const state = error
    ? { tone: 'danger' as const, label: error }
    : !health
      ? { tone: 'idle' as const, label: t('settings.lab.checking') }
      : health.ok
        ? { tone: 'ok' as const, label: t('settings.lab.up', { ms: health.ms }) }
        : { tone: 'danger' as const, label: health.status ? t('settings.lab.down_code', { code: health.status }) : t('settings.lab.down') }
  return (
    <SettingsRow
      data-health={id}
      label={t(`settings.account.${id}_url`)}
      hint={
        <span className="flex flex-col gap-0.5">
          <span>{t(`settings.account.${id}_url_hint`)}</span>
          <span className="truncate font-mono">{url}</span>
        </span>
      }
      below={
        draft === null ? undefined : (
          <form onSubmit={(e) => void save(e)} className="flex items-center gap-2">
            <Input autoFocus aria-label={t(`settings.account.${id}_url`)} value={draft} onChange={(e) => setDraft(e.target.value)} />
            <Button onClick={() => setDraft(null)}>{t('common.cancel')}</Button>
            <Button type="submit" variant="primary" disabled={busy || !draft.trim() || draft.trim() === url}>
              {t('common.save')}
            </Button>
          </form>
        )
      }
    >
      <span role="status">
        <Status tone={state.tone} label={state.label} />
      </span>
      {draft === null ? (
        <Button size="sm" variant="secondary" onClick={() => setDraft(url)}>
          {t('settings.lab.change_url')}
        </Button>
      ) : null}
    </SettingsRow>
  )
}
