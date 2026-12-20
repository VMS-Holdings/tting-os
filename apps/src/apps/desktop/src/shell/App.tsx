// 앱 셸: 창 전체 높이 사이드바 | heading + 경고 띠 + 살려 둔 화면(keep-alive). 설정은 사이드바 자리에 메뉴를, 화면 자리에 내용을 연다.
// 화면 형태가 바탕화면이면 같은 화면들을 창으로 띄운다(os/OsDesktop).
import { Banner, Button, ErrorLine, Toaster, TooltipProvider, TopStrip, toast } from '@tting-os/ui'
import * as React from 'react'
import { watchFileDrag } from '../parts/plugin-drag'
import { call, errorText, legacyDataNotice, onShellEvent, watchdogRestart, watchdogState } from '../api'
import type { WatchdogState } from '../api-types'
import { tKey, useT, t as tt } from '../i18n'
import { PluginAskDialog } from '../parts/plugin-grants'
import { locOf } from '../screens/explorer/model'
import { SCREENS } from '../screens/registry'
import SearchDialog from '../screens/search/SearchDialog'
import { isMenu } from '../screens/settings/menus'
import { SettingsNav } from '../screens/settings/SettingsNav'
import { SettingsScreen } from '../screens/settings/SettingsScreen'
import { SettingsProvider, useSettings } from '../screens/settings/useSettings'
import { handleShellActions, runInPlace, shellAction } from './actions'
import { Assistant } from './Assistant'
import { held, interrupted, released, setHoldTimes, useAssistantMode } from './assistant-state'
import { useLatest, useServerEvent } from './data'
import { useDoctorFailures } from './use-doctor'
import { startNewTask } from './float'
import { FloatInput } from './FloatInput'
import { Heading } from './Heading'
import { watchHold } from './hold'
import { LiveWork } from './LiveWork'
import { MergeDialog } from './MergeDialog'
import { back, forward, fromTarget, go, peekRoute, type Route, type ScreenId, useRoute } from './nav'
import { NewProjectDialog } from './NewProjectDialog'
import { Notices } from './Notices'
import { canOpen, type NoticeTarget, openNotice } from './open-notice'
import { OsDesktop } from './os/OsDesktop'
import { closeWin, peekShellMode, useShellMode } from './os/store'
import { handleZoomKey } from './zoom-app'
import { isTyping } from './shortcuts'
import { Sidebar } from './Sidebar'
import { Tutorial } from './Tutorial'
import { UpdateBadge } from './UpdateBadge'
import { UsageRings } from './UsageRings'
import { goPlace, PLACES, remember } from './views'
import { useTheme } from './theme'
import { WorkspaceDialog } from './WorkspaceDialog'
import { undoLast } from './undo'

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
      <PluginAskDialog />
      <Tutorial />
      <Toaster theme={theme} />
    </TooltipProvider>
  )
}

type FrameScreen = Exclude<Route['screen'], 'settings'>

/** 합치기를 스스로 받는 화면: 할 일 화면과 Explorer 폴더 화면(보관함 빼고). 새 할 일은 어느 화면에서나 셸의 떠 있는 입력이 받는다 */
const ownsMerge = (r: Route): boolean => r.screen === 'tasks' || (r.screen === 'explorer' && locOf(r).view !== 'archive')

function Shell() {
  const t = useT()
  const route = useRoute()
  const [searchOpen, setSearchOpen] = React.useState(false)
  const [mergeOpen, setMergeOpen] = React.useState(false)
  const [projectOpen, setProjectOpen] = React.useState(false)
  const [workspaceOpen, setWorkspaceOpen] = React.useState(false)
  const memoCount = useLatest('app.memos', {}, { scopes: ['memos', 'tasks'] }).data?.inbox.length ?? 0
  const mailCount = useLatest('mail.list', {}, { scopes: ['outputs'] }).data?.waiting ?? 0
  const failed = useDoctorFailures()
  const { data: settings } = useSettings()
  const [wd, setWd] = React.useState<WatchdogState>('healthy')
  const [lastScreen, setLastScreen] = React.useState<Route>({ screen: 'today' })
  const [lastSettings, setLastSettings] = React.useState<Route>({ screen: 'settings' })
  const desktop = useShellMode() === 'desktop'

  const [frames, setFrames] = React.useState<Map<string, Route>>(() => new Map())
  React.useEffect(() => {
    if (route.screen === 'settings') return setLastSettings(route)
    remember(route)
    setLastScreen(route)
    setFrames((m) => new Map(m).set(route.screen, route))
  }, [route])

  useServerEvent((e) => {
    if (e.kind === 'open_screen') {
      const to = fromTarget(e.data.route)
      if (to) go(to)
      return
    }
    // 앱 알림을 끈 종류는 토스트도 띄우지 않는다 (OS 알림은 데스크톱 메인이 따로 본다)
    if (e.kind !== 'notice' || e.data.app === false || e.data.quiet) return
    const { id, route } = e.data
    toast(tKey(e.data.key, e.data.vars), { level: e.data.level, onClick: canOpen(route) ? () => openNotice({ id, route }) : undefined })
  })

  React.useEffect(() => {
    const onWd = (s: WatchdogState) => {
      setWd(s)
      void legacyDataNotice().then((k) => {
        if (k === 'shell.legacy_data_found') toast(tt('shell.legacy_data_found'), { level: 'warn' })
      })
    }
    void watchdogState().then(onWd)
    const offs: (() => void)[] = []
    void onShellEvent<WatchdogState>('tting-os://watchdog', onWd).then((f) => offs.push(f))
    void onShellEvent<NoticeTarget>('tting-os://route', openNotice).then((f) => offs.push(f))
    return () => offs.forEach((f) => f())
  }, [])

  React.useEffect(watchFileDrag, [])

  // 대화가 `current_screen` 으로 지금 화면을 물을 수 있게 알려 둔다
  React.useEffect(() => void call('assistant.screen', { screen: route }).catch((e: unknown) => console.debug('[assistant.screen]', e)), [route])

  const mac = (settings?.platform ?? 'macos').startsWith('macos')
  const hold = settings?.assistant.hold
  const voiceOn = settings?.assistant.voice.enabled
  React.useEffect(() => {
    if (hold) setHoldTimes({ showMs: hold.show_ms, voiceMs: voiceOn ? hold.voice_ms : null })
  }, [hold, voiceOn])
  React.useEffect(() => watchHold({ mac: () => mac, tick: held, release: released, cancel: interrupted }), [mac])
  const assistantOut = useAssistantMode() !== 'idle'

  // 보기 칸에서 다른 화면을 열면 초점이 가려진 칸에 남아 Esc 같은 셸 단축키가 듣지 않는다
  React.useEffect(() => {
    const el = document.activeElement
    if (el instanceof HTMLIFrameElement && el.closest('[data-screen][hidden]')) (el.blur(), window.focus())
  }, [route])

  React.useEffect(
    () =>
      handleShellActions((a) => {
        if (a === 'search') setSearchOpen(true)
        else if (a === 'new_project') setProjectOpen(true)
        else if (a === 'new_workspace') setWorkspaceOpen(true)
        else if (a === 'new_task') {
          // 바탕화면 형태에서는 새 할 일 입력이 대화 창 안에 있다
          if (peekShellMode() === 'desktop' && peekRoute().screen !== 'rooms') go({ screen: 'rooms' })
          startNewTask()
        }
        else runInPlace(a, ownsMerge(peekRoute()), () => setMergeOpen(true))
      }),
    [],
  )
  // 창에서 다른 화면으로 가면 창을 닫는다
  React.useEffect(() => setMergeOpen(false), [route])

  // 전역 단축키 (shortcuts.ts)
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey
      if (handleZoomKey(e) !== null) return
      if (mod && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setSearchOpen((o) => !o)
      } else if (mod && e.key === ',') {
        e.preventDefault()
        go({ screen: 'settings' })
      } else if (mod && e.key === '/') {
        e.preventDefault()
        go({ screen: 'help' })
      } else if (mod && (e.key === '[' || e.key === ']')) {
        e.preventDefault()
        if (e.key === '[') back()
        else forward()
      } else if (!mod && !e.altKey && !isTyping(e) && !document.querySelector('[role=dialog],[role=alertdialog]')) {
        const place = PLACES.find((p) => p.key === e.key)
        if (place) goPlace(place.id, peekRoute().screen)
        else if (e.key === 'z') void undoLast()
        else if (e.key === 'n' || e.key === 'N') {
          e.preventDefault()
          shellAction('new_task')
        }
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  // 설정은 화면들을 내리지 않고 가리기만 한다 (쓰던 글이 남게)
  const inSettings = route.screen === 'settings'
  const shown = inSettings ? lastScreen : route
  const menu = isMenu(route.tab) ? route.tab : 'appearance'
  const leaveSettings = () => go(lastScreen)
  const windowButtons = mac

  const status = (
    <>
      <LiveWork />
      <UsageRings />
      <Notices />
      <UpdateBadge />
    </>
  )
  const strips = (
    <>
      {settings?.dev_home ? (
        <Banner tone="warn" className="m-2">
          {t('common.dev_mode.banner', { path: settings.paths.home })}
        </Banner>
      ) : null}
      {wd === 'recovering' || wd === 'down' ? (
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
    </>
  )
  const float = (
    <div hidden={assistantOut}>
      <Boundary name="float">
        <FloatInput route={route} />
      </Boundary>
    </div>
  )
  const assistant = (
    <Boundary name="assistant">
      <Assistant />
    </Boundary>
  )
  const dialogs = (
    <>
      <SearchDialog open={searchOpen} onOpenChange={setSearchOpen} />
      <MergeDialog open={mergeOpen} onOpenChange={setMergeOpen} />
      <NewProjectDialog open={projectOpen} onOpenChange={setProjectOpen} />
      <WorkspaceDialog open={workspaceOpen} onOpenChange={setWorkspaceOpen} />
    </>
  )

  if (desktop) {
    const closeSettings = () => {
      closeWin('settings')
      go(lastScreen)
    }
    const renderScreen = (id: ScreenId, r: Route, active: boolean) => {
      if (id === 'settings') {
        const tab = isMenu(r.tab) ? r.tab : 'appearance'
        return (
          <div data-screen="settings" className="flex min-h-0 flex-1">
            <SettingsNav menu={tab} onBack={closeSettings} windowButtons={false} />
            <div className="relative flex min-w-0 flex-1 flex-col">
              <Boundary name="settings">
                <SettingsScreen menu={tab} route={r} onBack={closeSettings} />
              </Boundary>
            </div>
          </div>
        )
      }
      const Screen = SCREENS[id]
      return (
        <div data-screen={id} className="absolute inset-0 flex flex-col">
          <Boundary name={id}>
            <Screen route={r} active={active} />
          </Boundary>
        </div>
      )
    }
    return (
      <>
        <OsDesktop
          route={route}
          lastRoute={(id) => (id === 'settings' ? lastSettings : frames.get(id))}
          counts={{ note: memoCount, mail: mailCount }}
          windowButtons={windowButtons}
          status={status}
          strips={strips}
          renderScreen={renderScreen}
          float={float}
        >
          {assistant}
        </OsDesktop>
        {dialogs}
      </>
    )
  }

  return (
    <>
      <div data-shell-main className="flex h-screen w-screen overflow-hidden bg-bg text-ink">
        <Sidebar route={route} counts={{ note: memoCount, mail: mailCount }} windowButtons={windowButtons} hidden={inSettings} />
        {inSettings ? <SettingsNav menu={menu} onBack={leaveSettings} windowButtons={windowButtons} /> : null}
        <div className="flex min-w-0 flex-1 flex-col">
          <Heading route={route}>{status}</Heading>
          {strips}
          <main className="relative min-h-0 flex-1">
            {[...frames.entries()].map(([key, r]) => {
              const Screen = SCREENS[r.screen as FrameScreen]
              const active = key === route.screen
              return (
                <div key={key} data-screen={key} hidden={inSettings || key !== shown.screen} className="absolute inset-0 flex flex-col">
                  <Boundary name={key}>
                    <Screen route={active ? route : r} active={active} />
                  </Boundary>
                </div>
              )
            })}
            {inSettings ? (
              <div data-screen="settings" className="absolute inset-0 flex flex-col">
                <Boundary name="settings">
                  <SettingsScreen menu={menu} route={route} onBack={leaveSettings} />
                </Boundary>
              </div>
            ) : null}
            {float}
            {assistant}
          </main>
        </div>
      </div>
      {dialogs}
    </>
  )
}
