// 앱 셸: 왼쪽 사이드바(내장 플러그인 Window 묶음) + 화면. Settings 는 전체 화면이다 (02 §5-1).
import * as React from 'react'
import { Banner, SidebarItem, SidebarSection, Toaster, TooltipProvider } from '@tting-os/ui'
import { Settings as SettingsIcon, Sun } from 'lucide-react'
import { onWatchdog } from '../api'
import { useT } from '../i18n'
import { TodayScreen } from '../screens/TodayScreen'
import { SettingsScreen } from '../screens/settings/SettingsScreen'
import { SettingsProvider, useSettings } from '../screens/settings/useSettings'

type Screen = 'today' | 'settings'

export function App() {
  return (
    <TooltipProvider>
      <SettingsProvider>
        <Shell />
        <Toaster />
      </SettingsProvider>
    </TooltipProvider>
  )
}

function Shell() {
  const t = useT()
  const [screen, setScreen] = React.useState<Screen>(() => (location.hash === '#/settings' ? 'settings' : 'today'))
  const { data } = useSettings()
  const [server, setServer] = React.useState('healthy')
  React.useEffect(() => onWatchdog(setServer), [])
  // 주소 #/settings 로 바로 열기 (딥링크 · 화면 촬영)
  React.useEffect(() => {
    const onHash = () => setScreen(location.hash === '#/settings' ? 'settings' : 'today')
    window.addEventListener('hashchange', onHash)
    return () => window.removeEventListener('hashchange', onHash)
  }, [])
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === ',') {
        e.preventDefault()
        setScreen('settings')
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const banners = (
    <>
      {data?.dev_home ? (
        <Banner tone="warn" className="m-2">
          {t('common.dev_mode.banner', { path: data.paths.home })}
        </Banner>
      ) : null}
      {server === 'down' ? (
        <Banner tone="danger" className="m-2">
          {t('common.state.server_offline')}
        </Banner>
      ) : null}
    </>
  )

  if (screen === 'settings') {
    return (
      <div className="flex h-screen flex-col bg-bg text-ink">
        {banners}
        <SettingsScreen onBack={() => setScreen('today')} />
      </div>
    )
  }

  return (
    <div className="flex h-screen bg-bg text-ink">
      <nav aria-label={t('shell.nav.label')} className="flex w-nav shrink-0 flex-col bg-sidebar px-2 pt-10 pb-2 drag">
        <SidebarSection title={t('shell.nav.group_window')}>
          <SidebarItem icon={<Sun />} active={screen === 'today'} onClick={() => setScreen('today')}>
            {t('shell.nav.today')}
          </SidebarItem>
        </SidebarSection>
        <div className="flex-1" />
        <SidebarItem icon={<SettingsIcon />} shortcut="⌘," onClick={() => setScreen('settings')}>
          {t('shell.nav.settings')}
        </SidebarItem>
      </nav>
      <main className="flex min-w-0 flex-1 flex-col">
        {banners}
        <TodayScreen />
      </main>
    </div>
  )
}
