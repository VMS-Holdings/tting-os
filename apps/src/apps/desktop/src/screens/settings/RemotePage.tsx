// 설정 → 리모트: 폰 · 웹의 tting 에서 이 컴퓨터를 보고 시키게 켠다. 켜 둔 동안 통신 기록이 tting 서버에 최대 1일 남는다.
import { Status, Switch, type Tone } from '@tting-task-manager/ui'
import type { RemoteStatus } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const ENABLED = 'remote.enabled'
const TONES: Record<RemoteStatus['state'], Tone> = { off: 'idle', login_required: 'warn', connecting: 'accent', online: 'ok', unavailable: 'warn' }

export function RemotePage() {
  const t = useT()
  const { busy, set } = useSetter()
  const s = useLatest('remote.status', {}, { scopes: ['remote', 'settings', 'tting', 'accounts'] }).data
  if (!s) return null
  return (
    <SettingsPage title={t('settings.menu.remote')} description={t('settings.remote.description')}>
      <SettingsSection>
        <SettingsRow htmlFor="remote-enabled" label={t('settings.remote.enable')} hint={t('settings.remote.notice')}>
          <Switch id="remote-enabled" checked={s.enabled} disabled={busy} onCheckedChange={(v) => void set(ENABLED, v)} />
        </SettingsRow>
        <SettingsRow label={s.name ?? t('settings.remote.this_computer')} hint={s.name ? t('settings.remote.name_hint') : undefined}>
          <span role="status" data-remote-state={s.state}>
            <Status tone={TONES[s.state]} pulse={s.state === 'connecting'} label={t(`settings.remote.state.${s.state}`)} />
          </span>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
