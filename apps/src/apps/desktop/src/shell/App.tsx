// 앱 셸: 창 전체 높이 사이드바 | heading + 경고 띠 + 살려 둔 화면(keep-alive). 설정은 사이드바 자리에 메뉴를, 화면 자리에 내용을 연다.
import { Banner, Button, ErrorLine, Toaster, TooltipProvider, TopStrip, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { watchFileDrag } from '../parts/plugin-drag'
import { call, errorText, legacyDataNotice, onShellEvent, watchdogRestart, watchdogState } from '../api'
import type { WatchdogState } from '../api-types'
import { tKey, useT, t as tt } from '../i18n'
import { useSideLive } from '../parts/live'
import { PluginAskDialog } from '../parts/plugin-grants'
import { providerName } from '../parts/providers'
import { locOf } from '../screens/explorer/model'
import { SCREENS } from '../screens/registry'
import SearchDialog from '../screens/search/SearchDialog'
import { isMenu } from '../screens/settings/menus'
import { SettingsNav } from '../screens/settings/SettingsNav'
import { SettingsScreen } from '../screens/settings/SettingsScreen'
import { SettingsProvider, useSettings } from '../screens/settings/useSettings'
import { MessageDialog } from '../screens/today/MessageDialog'
import { handleShellActions, runInPlace, shellAction } from './actions'
import { Assistant } from './Assistant'
import { dismiss, isCallOn, setCallOn, summon, useAssistantMode } from './assistant-state'
import { CliReadyProvider, useCliReady } from './CliReady'
import { DESKTOP_NAMES, desktopOnly } from './clis'
import { CliSetup } from './CliSetup'
import { useLatest, useServerEvent } from './data'
import { deskOpenApp, onDesk } from './desk'
import { ErrorHelp, openErrorHelp } from './error-help'
import { useDoctorFailures } from './use-doctor'
import { startNewTask } from './float'
import { FloatInput } from './FloatInput'
import { Heading } from './Heading'
import { holdFromDesk, watchHold } from './hold'
import { LiveWork } from './LiveWork'
import { MergeDialog } from './MergeDialog'
import { back, forward, fromTarget, go, peekRoute, replace, type Route, useRoute } from './nav'
import { NewProjectDialog } from './NewProjectDialog'
import { Notices } from './Notices'
import { QuitDialog } from './QuitDialog'
import { useRail } from './rail'
import { canOpen, type NoticeTarget, openNotice } from './open-notice'
import { handleZoomKey } from './zoom-app'
import { isTyping } from './shortcuts'
import { Sidebar } from './Sidebar'
import { Tutorial } from './Tutorial'
import { UpdateBadge } from './UpdateBadge'
import { useUsageScreen } from './usage'
import { UsageAsk } from './UsageAsk'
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
      <ErrorHelp onHelp={(ask) => void openErrorHelp(ask)}>
        <SettingsProvider>
          <CliReadyProvider>
            <Shell />
          </CliReadyProvider>
        </SettingsProvider>
        <PluginAskDialog />
        <Toaster theme={theme} />
      </ErrorHelp>
    </TooltipProvider>
  )
}

const closeMessage = () => replace({ screen: 'today' })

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
  const [askLater, setAskLater] = React.useState(false)
  const memoCount = useLatest('app.memos', {}, { scopes: ['memos', 'tasks'] }).data?.inbox.length ?? 0
  const mailCount = useLatest('mail.list', {}, { scopes: ['outputs'] }).data?.waiting ?? 0
  const sideLive = useSideLive()
  const failed = useDoctorFailures()
  const { clis, none: noCli, setup: settingUp, openSetup } = useCliReady()
  const { data: settings } = useSettings()
  const [wd, setWd] = React.useState<WatchdogState>('healthy')
  const [lastScreen, setLastScreen] = React.useState<Route>({ screen: 'today' })

  const [frames, setFrames] = React.useState<Map<string, Route>>(() => new Map())
  React.useEffect(() => {
    if (route.screen === 'settings') return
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
    void onShellEvent<WatchdogState>('tting-task-manager://watchdog', onWd).then((f) => offs.push(f))
    void onShellEvent<NoticeTarget>('tting-task-manager://route', openNotice).then((f) => offs.push(f))
    return () => offs.forEach((f) => f())
  }, [])

  React.useEffect(watchFileDrag, [])

  // 대화가 `current_screen` 으로 지금 화면을 물을 수 있게 알려 둔다
  React.useEffect(() => void call('assistant.screen', { screen: route }).catch((e: unknown) => console.debug('[assistant.screen]', e)), [route])

  useUsageScreen(route)
  const askUsage = settings?.telemetry.usage === null && !askLater

  const mac = (settings?.platform ?? 'macos').startsWith('macos')
  const callOn = settings?.assistant.call.enabled
  React.useEffect(() => {
    if (callOn !== undefined) setCallOn(callOn)
  }, [callOn])
  React.useEffect(() => watchHold({ on: isCallOn, twice: summon }), [])
  React.useEffect(
    () =>
      onDesk((e) => {
        if (e.kind === 'widget_out') dismiss()
        // 앱 창이 키 입력을 받지 않을 때 부른 것이라 글을 받게 앞으로 가져온다
        else if (e.kind === 'app_hold' && holdFromDesk(e.on, e.ms)) void deskOpenApp()
      }),
    [],
  )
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
        else if (a === 'new_task') startNewTask()
        else if (a === 'cli_setup') openSetup()
        else runInPlace(a, ownsMerge(peekRoute()), () => setMergeOpen(true))
      }),
    [],
  )
  // 창에서 다른 화면으로 가면 창을 닫는다
  React.useEffect(() => setMergeOpen(false), [route])

  // 전역 단축키 (shortcuts.ts). 준비 화면이 앱을 가린 동안에는 크기 조절만 받는다
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey
      if (handleZoomKey(e) !== null || settingUp) return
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
  }, [settingUp])

  // 설정은 화면들을 내리지 않고 가리기만 한다 (쓰던 글이 남게)
  const inSettings = route.screen === 'settings'
  const shown = inSettings ? lastScreen : route
  const menu = isMenu(route.tab) ? route.tab : 'appearance'
  const leaveSettings = () => go(lastScreen)
  const windowButtons = mac
  const rail = useRail()
  const signIn = clis?.find((c) => c.installed)
  const appOnly = clis?.find(desktopOnly)

  return (
    <>
      {settingUp ? (
        <div data-shell-main className="flex h-screen w-screen flex-col overflow-hidden bg-bg text-ink">
          <div data-tauri-drag-region className="app-drag h-heading shrink-0" />
          <CliSetup platform={settings?.platform ?? 'macos'} />
        </div>
      ) : null}
      <div data-shell-main={settingUp ? undefined : ''} hidden={!!settingUp} className="flex h-screen w-screen overflow-hidden bg-bg text-ink">
        <Sidebar route={route} counts={{ note: memoCount, mail: mailCount }} live={sideLive} windowButtons={windowButtons} hidden={inSettings} />
        {inSettings ? <SettingsNav menu={menu} onBack={leaveSettings} windowButtons={windowButtons} /> : null}
        <div className="flex min-w-0 flex-1 flex-col">
          <Heading route={route} clear={rail && windowButtons && !inSettings}>
            <LiveWork />
            <UsageRings />
            <Notices />
            <UpdateBadge />
          </Heading>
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
          {noCli ? (
            <TopStrip
              tone="danger"
              actions={
                <Button size="sm" variant="ghost" onClick={() => (inSettings && leaveSettings(), openSetup())}>
                  {t('shell.cli_prepare')}
                </Button>
              }
            >
              {signIn ? t('shell.cli_strip_login', { name: providerName(signIn.id) }) : appOnly ? t('shell.cli_strip_desktop', DESKTOP_NAMES[appOnly.id]) : t('shell.cli_strip_missing')}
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
            <div hidden={assistantOut}>
              <Boundary name="float">
                <FloatInput route={route} />
              </Boundary>
            </div>
            <Boundary name="assistant">
              <Assistant />
            </Boundary>
          </main>
        </div>
      </div>
      <SearchDialog open={searchOpen} onOpenChange={setSearchOpen} />
      <MergeDialog open={mergeOpen} onOpenChange={setMergeOpen} />
      <NewProjectDialog open={projectOpen} onOpenChange={setProjectOpen} />
      {route.screen === 'today' && route.key ? <MessageDialog key={route.key} id={route.key} onClose={closeMessage} /> : null}
      <WorkspaceDialog open={workspaceOpen} onOpenChange={setWorkspaceOpen} />
      {askUsage ? <UsageAsk onSkip={() => setAskLater(true)} /> : null}
      {settings && !askUsage && settingUp === false ? <Tutorial /> : null}
      <QuitDialog />
    </>
  )
}
