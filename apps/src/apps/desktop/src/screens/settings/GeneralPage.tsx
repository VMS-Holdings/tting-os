import * as React from 'react'
import { Button, Switch } from '@tting-os/ui'
import { shell } from '../../api'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { startTutorial } from '../../shell/tour'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

export function GeneralPage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  const [switching, setSwitching] = React.useState(false)
  if (!data) return null
  const setAutostart = async (on: boolean) => {
    setSwitching(true)
    if (await act(shell('autostart_set', { on }).then(() => true))) await set('autostart', on)
    setSwitching(false)
  }
  return (
    <SettingsPage title={t('settings.menu.general')} description={t('settings.general.description')}>
      <SettingsSection>
        <SettingsRow htmlFor="autostart" label={t('settings.general.autostart')} hint={t('settings.general.autostart_hint')}>
          <Switch id="autostart" checked={data.autostart} disabled={busy || switching} onCheckedChange={(v) => void setAutostart(v)} />
        </SettingsRow>
        <SettingsRow label={t('settings.general.data_folder')} hint={t('settings.general.data_folder_hint')}>
          <Button size="sm" variant="secondary" onClick={() => void act(shell('reveal_path', { path: data.paths.home }))}>
            {t('settings.general.reveal')}
          </Button>
        </SettingsRow>
        <SettingsRow label={t('settings.general.tour')} hint={t('settings.general.tour_hint')}>
          <Button size="sm" variant="secondary" onClick={startTutorial}>
            {t('shell.tour_replay')}
          </Button>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
