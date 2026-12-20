// 바탕화면 셸: 메뉴 막대 | 배경 · 폴더 아이콘 · 위젯 · 창 | Dock, 그 위에 Apps 화면.
// 창은 화면마다 하나이고 route 가 가리키는 창이 지금 화면이다. 대화 창(할 일 대화 · 일반 대화 · 입력)과 할 일 창(할 일 · 할 일 폴더)만 화면 둘을 함께 품는다.
import { MenuItem, MenuSeparator, PointMenu, Segmented } from '@tting-os/ui'
import * as React from 'react'
import { useT } from '../../i18n'
import { grantFolder } from '../../screens/disk/ops'
import { shellAction } from '../actions'
import { go, type Route, type ScreenId } from '../nav'
import { sideRoute } from '../views'
import { APP_LABEL } from './apps'
import { OsChatApp } from './OsChatApp'
import { OsDeskIcons } from './OsDeskIcons'
import { OsDock } from './OsDock'
import { OsLauncher } from './OsLauncher'
import { OsMenuBar } from './OsMenuBar'
import { OsScreenStack } from './OsScreenStack'
import { OsWelcome } from './OsWelcome'
import { OsWidgets } from './OsWidgets'
import { OsWindow } from './OsWindow'
import { closeWin, frontWin, hideAllWins, openWin, patchWin, peekWins, pruneWins, useOs } from './store'
import { CHAT_WIN, GROUPS, type GroupWin, isGroupWin, TASK_WIN, topWin, winOf } from './windows'

/** 예전 판이 저장해 둔 창 가운데 지금도 있는 창 */
const isWin = (id: string): boolean => id in APP_LABEL && winOf(id as ScreenId) === id

interface Props {
  route: Route
  /** 화면마다 마지막으로 본 자리 */
  lastRoute: (id: ScreenId) => Route | undefined
  counts: Partial<Record<ScreenId, number>>
  windowButtons: boolean
  /** 메뉴 막대 오른쪽 (진행 중인 작업 · AI 사용량 · 알림 · 업데이트) */
  status: React.ReactNode
  /** 메뉴 막대 아래 경고 띠 */
  strips: React.ReactNode
  /** 창 안에 그릴 화면. 지금 화면만 active 다 */
  renderScreen: (id: ScreenId, route: Route, active: boolean) => React.ReactNode
  /** 대화 창 안에 그릴 할 일 · 대화 입력 */
  float: React.ReactNode
  children?: React.ReactNode
}

export function OsDesktop({ route, lastRoute, counts, windowButtons, status, strips, renderScreen, float, children }: Props) {
  const t = useT()
  const stored = useOs().wins
  const wins = React.useMemo(() => stored.filter((w) => isWin(w.id)), [stored])
  React.useLayoutEffect(() => pruneWins(isWin), [])
  const desk = React.useRef<HTMLDivElement>(null)
  const [apps, setApps] = React.useState(false)
  const [menu, setMenu] = React.useState<{ x: number; y: number } | null>(null)
  /** 묶음 창마다 보고 있는 화면 */
  const [tabs, setTabs] = React.useState<Record<GroupWin, ScreenId>>({ rooms: 'rooms', tasks: 'tasks' })
  /** 묶음 창 안에서 한 번이라도 연 화면 */
  const [opened, setOpened] = React.useState<ReadonlySet<ScreenId>>(() => new Set())
  const area = () => ({ w: desk.current?.clientWidth ?? window.innerWidth, h: desk.current?.clientHeight ?? window.innerHeight })
  const routeOf = (id: ScreenId): Route => lastRoute(id) ?? sideRoute(id)

  // 어디서 화면을 바꾸든(단축키 · 알림 · 창 안의 이동) 그 화면의 창이 앞에 온다
  React.useLayoutEffect(() => {
    const s = route.screen
    const win = winOf(s)
    openWin(win, area())
    if (!isGroupWin(win)) return
    setTabs((t) => (t[win] === s ? t : { ...t, [win]: s }))
    setOpened((o) => (o.has(s) ? o : new Set(o).add(s)))
  }, [route])

  const front = topWin(wins)?.id ?? null
  /** 지금 화면이 뜬 창. 그 창이 보이는 동안만 */
  const current = wins.some((w) => w.id === winOf(route.screen) && !w.min) ? winOf(route.screen) : null
  /** 창을 앞으로 가져올 때 갈 자리: 묶음 창은 보던 화면으로 */
  const screenOf = (win: ScreenId): ScreenId => (isGroupWin(win) ? tabs[win] : win)

  const open = (id: ScreenId) => {
    openWin(winOf(id), area())
    go(routeOf(screenOf(id)))
  }
  const focus = (win: ScreenId) => {
    frontWin(win)
    go(routeOf(screenOf(win)))
  }
  /** 지금 화면의 창이 사라지면 남은 창 가운데 맨 위 창이 지금 화면이 된다 */
  const handOver = (gone: ScreenId) => {
    if (gone !== winOf(route.screen)) return
    const next = topWin(peekWins().filter((w) => w.id !== gone))
    if (next) go(routeOf(screenOf(next.id)))
  }
  const close = (win: ScreenId) => {
    closeWin(win)
    if (isGroupWin(win)) setOpened((o) => new Set([...o].filter((s) => winOf(s) !== win)))
    handOver(win)
  }
  const minimize = (win: ScreenId) => {
    patchWin(win, { min: true })
    handOver(win)
  }
  const screen = (id: ScreenId) => {
    const active = current === winOf(id) && route.screen === id
    return renderScreen(id, active ? route : routeOf(id), active)
  }

  return (
    <div data-shell-main data-os-shell className="flex h-screen w-screen flex-col overflow-hidden bg-wall-0 text-ink">
      <div className="relative min-h-0 flex-1">
        <div aria-hidden className="absolute inset-0 overflow-hidden bg-linear-to-br from-wall-1 via-wall-0 to-wall-2">
          <div className="absolute -top-32 -left-24 size-96 rounded-full bg-wall-2 opacity-70 blur-3xl" />
          <div className="absolute -top-24 right-1/4 size-96 rounded-full bg-wall-1 opacity-80 blur-3xl" />
          <div className="absolute -bottom-32 left-1/4 h-96 w-2/3 rounded-full bg-wall-3 blur-3xl" />
          <div className="absolute -right-24 -bottom-40 h-96 w-1/2 rounded-full bg-wall-4 opacity-80 blur-3xl" />
        </div>
        <div className="absolute inset-0 isolate flex flex-col">
          <OsMenuBar windowButtons={windowButtons} onOpen={open}>
            {status}
          </OsMenuBar>
          {strips}
          <div
            ref={desk}
            data-os-desk
            className="relative min-h-0 flex-1 overflow-hidden"
            onContextMenu={(e) => {
              // 창 · 위젯 위가 아닌 빈 바탕화면에서만
              if (e.target !== e.currentTarget && !(e.target as HTMLElement).closest('[data-os-icons]')) return
              if ((e.target as HTMLElement).closest('button')) return
              e.preventDefault()
              setMenu({ x: e.clientX, y: e.clientY })
            }}
          >
            <OsDeskIcons />
            <OsWidgets />
            <OsWelcome />
            {wins.map((w) => (
              <OsWindow
                key={w.id}
                win={w}
                title={t(APP_LABEL[w.id])}
                center={
                  w.id === TASK_WIN ? (
                    <Segmented<ScreenId>
                      aria-label={t(APP_LABEL[w.id])}
                      value={tabs.tasks}
                      onChange={(id) => go(routeOf(id))}
                      options={GROUPS.tasks.map((id) => ({ value: id, label: t(APP_LABEL[id]) }))}
                    />
                  ) : undefined
                }
                focused={w.id === front}
                buttonsLeft={windowButtons}
                onFocus={() => focus(w.id)}
                onClose={() => close(w.id)}
                onMinimize={() => minimize(w.id)}
                onPatch={(patch) => patchWin(w.id, patch)}
              >
                {w.id === CHAT_WIN ? (
                  <OsChatApp
                    route={current === CHAT_WIN ? route : routeOf(tabs.rooms)}
                    active={current === CHAT_WIN}
                    tab={tabs.rooms as (typeof GROUPS.rooms)[number]}
                    opened={opened}
                    renderScreen={screen}
                    float={current === CHAT_WIN ? float : null}
                  />
                ) : w.id === TASK_WIN ? (
                  <OsScreenStack screens={GROUPS.tasks} tab={tabs.tasks as (typeof GROUPS.tasks)[number]} opened={opened} renderScreen={screen} />
                ) : (
                  screen(w.id)
                )}
              </OsWindow>
            ))}
            {children}
          </div>
          <OsDock open={new Set(wins.map((w) => w.id))} counts={counts} onOpen={open} onApps={() => setApps(true)} />
        </div>
        {menu ? (
          <PointMenu at={menu} onClose={() => setMenu(null)} data-testid="desk-menu">
            <MenuItem onSelect={() => void grantFolder()}>{t('disk.add')}</MenuItem>
            <MenuItem onSelect={() => open('disk')}>{t('shell.view_explorer')}</MenuItem>
            <MenuSeparator />
            <MenuItem shortcut="N" onSelect={() => window.setTimeout(() => shellAction('new_task'))}>
              {t('shell.new_task')}
            </MenuItem>
            <MenuItem onSelect={hideAllWins}>{t('os.show_desktop')}</MenuItem>
            <MenuSeparator />
            <MenuItem shortcut="⌘," onSelect={() => go({ screen: 'settings' })}>
              {t('shell.nav_settings')}
            </MenuItem>
          </PointMenu>
        ) : null}
        {apps ? (
          <OsLauncher
            onClose={() => setApps(false)}
            onOpen={(id) => {
              setApps(false)
              open(id)
            }}
          />
        ) : null}
      </div>
    </div>
  )
}
