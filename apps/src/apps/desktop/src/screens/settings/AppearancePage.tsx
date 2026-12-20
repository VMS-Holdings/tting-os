import { Select } from '@tting-os/ui'
import { LANG_NAMES, type Lang } from '@tting-os/i18n'
import { setLang, useT } from '../../i18n'
import { setShellMode, type ShellMode, useShellMode } from '../../shell/os/store'
import { setTheme } from '../../shell/theme'
import { ZOOM_STEPS, zoomPct } from '../../shell/zoom'
import { setZoom, useZoom } from '../../shell/zoom-app'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

export function AppearancePage() {
  const t = useT()
  const { data, set } = useSetter()
  const zoom = useZoom()
  const shellMode = useShellMode()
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
        <SettingsRow label={t('os.shell_row')} hint={t('os.shell_hint')}>
          <Select
            className="w-40"
            aria-label={t('os.shell_row')}
            value={shellMode}
            onValueChange={(v) => setShellMode(v as ShellMode)}
            options={[
              { value: 'classic', label: t('os.shell_classic') },
              { value: 'desktop', label: t('os.shell_desktop') },
            ]}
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
        <SettingsRow label={t('settings.appearance.zoom')} hint={t('settings.appearance.zoom_hint')}>
          <Select
            className="w-28"
            aria-label={t('settings.appearance.zoom')}
            value={String(zoom)}
            onValueChange={(v) => setZoom(Number(v))}
            options={[...new Set<number>([...ZOOM_STEPS, zoom])].sort((a, b) => a - b).map((z) => ({ value: String(z), label: `${zoomPct(z)}%` }))}
          />
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}
