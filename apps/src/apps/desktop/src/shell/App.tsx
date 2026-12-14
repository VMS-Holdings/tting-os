// 앱 셸: 사이드바 + 살려 둔 화면(keep-alive) + 경고 띠 + 검색 · 알림 토스트. 설정은 전체 화면이다 (b07 §2 · §4, 02 §5-1).
import { Banner, Button, ErrorLine, Toaster, TooltipProvider, TopStrip, toast } from '@tting-os/ui'
import * as React from 'react'
import { errorText, onShellEvent, watchdogRestart, watchdogState } from '../api'
import type { WatchdogState } from '../api-types'
import { useT, t as tt } from '../i18n'
import { SCREENS } from '../screens/registry'
import SearchDialog from '../screens/search/SearchDialog'
import { isMenu, SettingsScreen } from '../screens/settings/SettingsScreen'
import { SettingsProvider, useSettings } from '../screens/settings/useSettings'
import { useLatest, useServerEvent } from './data'
import { back, fromTarget, go, type Route, useRoute } from './nav'
import { isTyping, NUMBER_SCREENS } from './shortcuts'
import { Sidebar } from './Sidebar'
import { useTheme } from './theme'
import { undoLast } from './undo'
import { loadWorkspaces } from './workspace'

/** 화면 하나가 깨져도 셸은 산다 (data-render-error 로 E2E 가 잡는다) */
class Boundary extends React.Component<{ children: React.ReactNode; name: string }, { error: string | null }> {
  state = { error: null as string | null }
  static getDerivedStateFromError(e: unknown) {
    return { error: errorText(e) }
  }
  componentDidCatch(e: unknown) {
    console.error(`[${this.props.name}]`, e)
  }
  render() {
    if (this.state.error)
      return (
        <div data-render-error={this.props.name} className="p-6">
          <ErrorLine onRetry={() => this.setState({ error: null })} retryLabel={tt('common.retry')}>
            {tt('shell.render_error')}: {this.state.error}
          </ErrorLine>
        </div>
      )
    return this.props.children
  }
}

export function App() {
  const { theme } = useTheme()
  return (
    <TooltipProvider>
      <SettingsProvider>
        <Shell />
      </SettingsProvider>
      <Toaster theme={theme} />
    </TooltipProvider>
  )
}

type FrameScreen = Exclude<Route['screen'], 'settings'>

function Shell() {
  const t = useT()
  const route = useRoute()
  const [searchOpen, setSearchOpen] = React.useState(false)
  const memoCount = useLatest('app.memos', {}, { scopes: ['memos', 'tasks'] }).data?.inbox.length ?? 0
  const failed = useLatest('doctor.run', {}).data?.checks.filter((c) => !c.ok) ?? []
  const { data: settings } = useSettings()
  const [wd, setWd] = React.useState<WatchdogState>('healthy')
  const [lastScreen, setLastScreen] = React.useState<Route>({ screen: 'today' })

  React.useEffect(() => {
    void loadWorkspaces()
  }, [])

  const [frames, setFrames] = React.useState<Map<string, Route>>(() => new Map())
  React.useEffect(() => {
    if (route.screen === 'settings') return
    setLastScreen(route)
    setFrames((m) => new Map(m).set(route.screen, route))
  }, [route])

  useServerEvent((e) => {
    if (e.kind !== 'notice') return
    const to = fromTarget(e.data.route)
    toast(tt(e.data.key, e.data.vars), { level: e.data.level, onClick: to ? () => go(to) : undefined })
  })

  React.useEffect(() => {
    void watchdogState().then(setWd)
    const offs: (() => void)[] = []
    void onShellEvent<WatchdogState>('tting-os://watchdog', setWd).then((f) => offs.push(f))
    void onShellEvent<unknown>('tting-os://route', (r) => {
      const to = fromTarget(r)
      if (to) go(to)
    }).then((f) => offs.push(f))
    return () => offs.forEach((f) => f())
  }, [])

  // 전역 단축키 (b07 §4-2, shortcuts.ts)
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey
      if (mod && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setSearchOpen((o) => !o)
      } else if (mod && e.key === ',') {
        e.preventDefault()
        go({ screen: 'settings' })
      } else if (mod && e.key === '/') {
        e.preventDefault()
        go({ screen: 'help' })
      } else if (mod && e.key === '[') {
        e.preventDefault()
        back()
      } else if (!mod && !e.altKey && !isTyping(e) && !document.querySelector('[role=dialog],[role=alertdialog]')) {
        const screen = NUMBER_SCREENS[e.key]
        if (screen) go({ screen })
        else if (e.key === 'z') void undoLast()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const strips = (
    <>
      {settings?.dev_home ? (
        <Banner tone="warn" className="m-2">
          {t('common.dev_mode.banner', { path: settings.paths.home })}
        </Banner>
      ) : null}
      {wd !== 'healthy' ? (
        <TopStrip
          tone={wd === 'down' ? 'danger' : 'warn'}
          actions={
            <Button size="sm" variant="ghost" onClick={() => void watchdogRestart()}>
              {t('shell.restart_servers')}
            </Button>
          }
        >
          {wd === 'down' ? t('shell.server_down') : t('shell.server_recovering')}
        </TopStrip>
      ) : null}
    </>
  )

  if (route.screen === 'settings') {
    return (
      <div className="flex h-screen flex-col bg-bg text-ink">
        {/* 사이드바가 없는 화면이라 띠가 macOS 창 버튼과 겹치지 않게 비켜 둔다 */}
        <div className="ps-20">{strips}</div>
        <SettingsScreen
          menu={isMenu(route.tab) ? route.tab : 'appearance'}
          onMenu={(m) => go({ screen: 'settings', tab: m })}
          onBack={() => go(lastScreen)}
        />
        <SearchDialog open={searchOpen} onOpenChange={setSearchOpen} />
      </div>
    )
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-bg text-ink">
      <Sidebar route={route} memoCount={memoCount} onSearch={() => setSearchOpen(true)} />
      <main className="flex min-w-0 flex-1 flex-col">
        {strips}
        {failed.length ? (
          <TopStrip
            tone="warn"
            actions={
              <Button size="sm" variant="ghost" onClick={() => go({ screen: 'settings', tab: 'diagnostics' })}>
                {t('shell.doctor_open')}
              </Button>
            }
          >
            {t('shell.doctor_failed', { n: failed.length })} — {failed.map((c) => c.name).join(' · ')}
          </TopStrip>
        ) : null}
        <div className="relative min-h-0 flex-1">
          {[...frames.entries()].map(([key, r]) => {
            const Screen = SCREENS[r.screen as FrameScreen]
            const active = key === route.screen
            return (
              <div key={key} data-screen={key} hidden={!active} className="absolute inset-0 flex flex-col">
                <Boundary name={key}>
                  <Screen route={active ? route : r} active={active} />
                </Boundary>
              </div>
            )
          })}
        </div>
      </main>
      <SearchDialog open={searchOpen} onOpenChange={setSearchOpen} />
    </div>
  )
}
