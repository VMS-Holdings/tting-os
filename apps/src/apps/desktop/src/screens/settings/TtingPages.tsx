// 설정 → 계정(tting 로그인 · API 주소) · Marketplace. 토큰은 화면에 오지 않는다.
import * as React from 'react'
import { Button, Dot, Input, Switch, toast } from '@tting-os/ui'
import { fixtureMode, openUrl } from '../../api'
import { type MsgKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

export function AccountPage() {
  const t = useT()
  const status = useLatest('tting.status', {}, { scopes: ['tting', 'accounts'] })
  const { data, busy, set } = useSetter()
  const [api, setApi] = React.useState('')
  const [mcp, setMcp] = React.useState('')
  React.useEffect(() => {
    if (data) {
      setApi(data.tting.api_url)
      setMcp(data.tting.mcp_url)
    }
  }, [data])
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
      <SettingsSection title={t('settings.account.advanced')}>
        <SettingsRow htmlFor="tting-api" label={t('settings.account.api_url')} hint={t('settings.account.api_url_hint')}>
          <Input id="tting-api" size="sm" value={api} onChange={(e) => setApi(e.target.value)} />
          <Button size="sm" variant="secondary" disabled={busy || !data || api === data.tting.api_url} onClick={() => void set('tting.api_url', api.trim())}>
            {t('common.save')}
          </Button>
        </SettingsRow>
        <SettingsRow htmlFor="tting-mcp" label={t('settings.account.mcp_url')} hint={t('settings.account.mcp_url_hint')}>
          <Input id="tting-mcp" size="sm" value={mcp} onChange={(e) => setMcp(e.target.value)} />
          <Button size="sm" variant="secondary" disabled={busy || !data || mcp === data.tting.mcp_url} onClick={() => void set('tting.mcp_url', mcp.trim())}>
            {t('common.save')}
          </Button>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}

export function MarketplacePage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  if (!data) return null
  const rows: { path: string; id: string; on: boolean; label: MsgKey; hint: MsgKey }[] = [
    { path: 'tting.cloud_runs', id: 'cloud-runs', on: data.tting.cloud_runs, label: 'settings.marketplace.cloud_runs', hint: 'settings.marketplace.cloud_runs_hint' },
  ]
  return (
    <SettingsPage title={t('settings.menu.marketplace')} description={t('settings.menu_desc.marketplace')}>
      <SettingsSection>
        {rows.map((r) => (
          <SettingsRow key={r.path} htmlFor={r.id} label={t(r.label)} hint={t(r.hint)}>
            <Switch id={r.id} checked={r.on} disabled={busy} onCheckedChange={(v) => void set(r.path, v)} />
          </SettingsRow>
        ))}
      </SettingsSection>
    </SettingsPage>
  )
}
