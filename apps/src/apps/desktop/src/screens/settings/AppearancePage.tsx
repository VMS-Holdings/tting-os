import { Select } from '@tting-os/ui'
import { LANG_NAMES, type Lang } from '@tting-os/i18n'
import { setLang, useT } from '../../i18n'
import { setTheme } from '../../shell/theme'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

export function AppearancePage() {
  const t = useT()
  const { data, set } = useSetter()
  if (!data) return null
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
              void set('theme', v)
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
              void set('language', v)
            }}
            options={data.languages.map((l) => ({ value: l, label: LANG_NAMES[l as Lang] ?? l }))}
          />
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
