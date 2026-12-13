import * as React from 'react'
import { Button, Switch } from '@tting-os/ui'
import { call, shell } from '../../api'
import { useT } from '../../i18n'
import { SettingsPage, SettingsRow, SettingsSection, showError } from './parts'
import { useSettings } from './useSettings'

export function GeneralPage() {
  const t = useT()
  const { data, reload } = useSettings()
  const [busy, setBusy] = React.useState(false)
  if (!data) return null
  const setAutostart = async (on: boolean) => {
    setBusy(true)
    try {
      await shell('autostart_set', { on })
      await call('settings.set', { path: 'autostart', value: on, revision: data.revision })
      await reload()
    } catch (e) {
      showError(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <SettingsPage title={t('settings.menu.general')} description={t('settings.general.description')}>
      <SettingsSection>
        <SettingsRow htmlFor="autostart" label={t('settings.general.autostart')} hint={t('settings.general.autostart_hint')}>
          <Switch id="autostart" checked={data.autostart} disabled={busy} onCheckedChange={(v) => void setAutostart(v)} />
        </SettingsRow>
        <SettingsRow label={t('settings.general.data_folder')} hint={t('settings.general.data_folder_hint')}>
          <Button size="sm" variant="secondary" onClick={() => void shell('reveal_path', { path: data.paths.home }).catch(showError)}>
            {t('settings.general.reveal')}
          </Button>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
