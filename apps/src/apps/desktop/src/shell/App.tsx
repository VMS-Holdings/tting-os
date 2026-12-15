// 앱 셸: 창 전체 높이 사이드바 | heading + 경고 띠 + 살려 둔 화면(keep-alive). 설정도 같은 틀의 화면 자리에 연다.
import { Banner, Button, ErrorLine, Toaster, TooltipProvider, TopStrip, toast } from '@tting-os/ui'
import * as React from 'react'
import { watchFileDrag } from '../parts/plugin-drag'
import { errorText, legacyDataNotice, onShellEvent, watchdogRestart, watchdogState } from '../api'
import type { WatchdogState } from '../api-types'
import { tKey, useT, t as tt } from '../i18n'
import { PluginAskDialog } from '../parts/plugin-grants'
import { locOf } from '../screens/explorer/model'
import { SCREENS } from '../screens/registry'
import SearchDialog from '../screens/search/SearchDialog'
import { isMenu } from '../screens/settings/menus'
import { SettingsScreen } from '../screens/settings/SettingsScreen'
import { SettingsProvider, useSettings } from '../screens/settings/useSettings'
import { handleShellActions, runInPlace, type ScreenCommand, shellAction } from './actions'
import { useLatest, useServerEvent } from './data'
import { Heading } from './Heading'
import { LiveWork } from './LiveWork'
import { MergeDialog } from './MergeDialog'
import { back, forward, fromTarget, go, peekRoute, type Route, useRoute } from './nav'
import { NewProjectDialog } from './NewProjectDialog'
import { NewTaskDialog } from './NewTaskDialog'
import { Notices, readNotice } from './Notices'
import { isTyping } from './shortcuts'
import { Sidebar } from './Sidebar'
import { Tutorial } from './Tutorial'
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

/** 명령을 스스로 받는 화면: 할 일 화면은 합치기를, Explorer 폴더 화면(보관함 빼고)은 둘 다. 오늘 화면은 입력칸이 보일 때만 받는다 */
function ownsCommand(c: ScreenCommand, r: Route): boolean {
  if (r.screen === 'explorer') return locOf(r).view !== 'archive'
  return c === 'merge' && r.screen === 'tasks'
}

const DOCTOR_RETRY_MS = 10_000

function Shell() {
  const t = useT()
  const route = useRoute()
  const [searchOpen, setSearchOpen] = React.useState(false)
  const [newOpen, setNewOpen] = React.useState(false)
  const [mergeOpen, setMergeOpen] = React.useState(false)
  const [projectOpen, setProjectOpen] = React.useState(false)
  const [workspaceOpen, setWorkspaceOpen] = React.useState(false)
  const memoCount = useLatest('app.memos', {}, { scopes: ['memos', 'tasks'] }).data?.inbox.length ?? 0
  const mailCount = useLatest('mail.list', {}, { scopes: ['outputs'] }).data?.waiting ?? 0
  // 셸이 서버보다 먼저 뜨면 첫 검사가 기억 서버를 놓친다. 실패가 남아 있는 동안 다시 본다
  const [doctorRetry, setDoctorRetry] = React.useState(false)
  const failed = useLatest('doctor.run', {}, { pollMs: doctorRetry ? DOCTOR_RETRY_MS : undefined }).data?.checks.filter((c) => !c.ok) ?? []
  React.useEffect(() => setDoctorRetry(failed.length > 0), [failed.length])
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
    // 앱 알림을 끈 종류는 토스트도 띄우지 않는다 (OS 알림은 데스크톱 메인이 따로 본다)
    if (e.kind !== 'notice' || e.data.app === false) return
    const { id, route } = e.data
    const to = fromTarget(route)
    toast(tKey(e.data.key, e.data.vars), { level: e.data.level, onClick: to ? () => (void readNotice(id), go(to)) : undefined })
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
    void onShellEvent<unknown>('tting-os://route', (r) => {
      const to = fromTarget(r)
      if (to) go(to)
    }).then((f) => offs.push(f))
    return () => offs.forEach((f) => f())
  }, [])

  React.useEffect(watchFileDrag, [])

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
        else runInPlace(a, ownsCommand(a, peekRoute()), () => (a === 'merge' ? setMergeOpen : setNewOpen)(true))
      }),
    [],
  )
  // 창에서 다른 화면으로 가면(비슷한 할 일 열기 · 만들고 방 열기) 창을 닫는다
  React.useEffect(() => (setNewOpen(false), setMergeOpen(false)), [route])

  // 전역 단축키 (shortcuts.ts)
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

  return (
    <>
      <div data-shell-main className="flex h-screen w-screen overflow-hidden bg-bg text-ink">
        <Sidebar route={route} counts={{ note: memoCount, mail: mailCount }} windowButtons={(settings?.platform ?? 'macos').startsWith('macos')} />
        <div className="flex min-w-0 flex-1 flex-col">
          <Heading route={route}>
            <LiveWork />
            <UsageRings />
            <Notices />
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
                  <SettingsScreen menu={isMenu(route.tab) ? route.tab : 'appearance'} onMenu={(m) => go({ screen: 'settings', tab: m })} onBack={() => go(lastScreen)} />
                </Boundary>
              </div>
            ) : null}
          </main>
        </div>
      </div>
      <SearchDialog open={searchOpen} onOpenChange={setSearchOpen} />
      <NewTaskDialog open={newOpen} onOpenChange={setNewOpen} />
      <MergeDialog open={mergeOpen} onOpenChange={setMergeOpen} />
      <NewProjectDialog open={projectOpen} onOpenChange={setProjectOpen} />
      <WorkspaceDialog open={workspaceOpen} onOpenChange={setWorkspaceOpen} />
    </>
  )
}
