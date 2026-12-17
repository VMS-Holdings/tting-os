// 설정 → 계정(tting 로그인). 토큰은 화면에 오지 않는다.
import { Button, Dot, toast } from '@tting-os/ui'
import { fixtureMode, openUrl } from '../../api'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'

export function AccountPage() {
  const t = useT()
  const status = useLatest('tting.status', {}, { scopes: ['tting', 'accounts'] })
  const s = status.data

  const signIn = async () => {
    const o = await act('tting.sign_in', {})
    if (o?.kind === 'browser') {
      if (!fixtureMode) await openUrl(o.url)
      toast(t('market.sign_in_continue'), { level: 'info' })
    }
  }

  return (
    <SettingsPage title={t('settings.menu.account')} description={t('settings.menu_desc.account')}>
      <SettingsSection title={t('settings.account.tting')}>
        <SettingsRow label={s?.signed_in ? (s.identity ?? 'tting') : t('settings.account.signed_out')} hint={t('settings.account.hint')}>
          <span className="flex items-center gap-1.5 text-meta text-ink2">
            <Dot tone={s?.state === 'signed_in' ? 'ok' : s?.state === 'needs_reauth' ? 'warn' : 'idle'} />
            {t(`settings.account.state.${s?.state ?? 'signed_out'}`)}
          </span>
          {s?.state === 'signed_in' ? (
            <Button size="sm" variant="secondary" onClick={() => void act('tting.sign_out', {})}>
              {t('market.sign_out')}
            </Button>
          ) : (
            <Button size="sm" variant="primary" onClick={() => void signIn()}>
              {t('market.sign_in')}
            </Button>
          )}
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
