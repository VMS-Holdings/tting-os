import { Select } from '@tting-os/ui'
import { LANG_NAMES, type Lang } from '@tting-os/i18n'
import { call } from '../../api'
import { setLang, useT } from '../../i18n'
import { setTheme } from '../../shell/theme'
import { SettingsPage, SettingsRow, SettingsSection, showError } from './parts'
import { useSettings } from './useSettings'

export function AppearancePage() {
  const t = useT()
  const { data, reload } = useSettings()
  if (!data) return null
  const save = async (path: string, value: unknown) => {
    try {
      await call('settings.set', { path, value, revision: data.revision })
      await reload()
    } catch (e) {
      showError(e)
    }
  }
  return (
    <SettingsPage title={t('settings.menu.appearance')} description={t('settings.appearance.description')}>
      <SettingsSection>
        <SettingsRow label={t('settings.appearance.theme')} hint={t('settings.appearance.theme_hint')}>
          <Select
            className="w-40"
            aria-label={t('settings.appearance.theme')}
            value={data.theme}
            onValueChange={(v) => {
              setTheme(v as typeof data.theme)
              void save('theme', v)
            }}
            options={(['system', 'light', 'dark'] as const).map((v) => ({ value: v, label: t(`settings.theme.${v}`) }))}
          />
        </SettingsRow>
        <SettingsRow label={t('settings.appearance.language')} hint={t('settings.appearance.language_hint')}>
          <Select
            className="w-48"
            aria-label={t('settings.appearance.language')}
            value={data.language}
            onValueChange={(v) => {
              setLang(v)
              void save('language', v)
            }}
            options={data.languages.map((l) => ({ value: l, label: LANG_NAMES[l as Lang] ?? l }))}
          />
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
