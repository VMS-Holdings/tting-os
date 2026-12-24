// 내장 window 보기 칸의 진입점 (plugin-ui/window/index.html). 보기 이름으로 그릴 화면을 고른다.
import { Toaster, TooltipProvider } from '@tting-task-manager/ui'
import * as React from 'react'
import { createRoot } from 'react-dom/client'
import type { ServerEvent } from '../../api-types'
import { setFrameLang } from '../../i18n'
import { changesLive } from '../../parts/live'
import { ScreenLoading } from '../../parts/screen'
import { SlotViewsContext } from '../../parts/slot-views'
import { isScreenCommand, queueCommand } from '../../shell/actions'
import { ErrorHelp } from '../../shell/error-help'
import { followRoute, type Route } from '../../shell/nav'
import { pinTheme, useTheme } from '../../shell/theme'
import { followWorkspace } from '../../shell/workspace'
import * as bridge from './bridge'
import { followTour, installRuntime, serverEvent } from './runtime'
import { SCREEN_VIEWS } from './screens'
import { WindowView } from './WindowView'
import '../../styles.css'

installRuntime()

const root = createRoot(document.getElementById('root')!)
type State = { init: bridge.FrameInit; context: bridge.FrameContext | null; route: Route; active: boolean; tick: number }
let state: State | null = null

/** 셸이 아래에 입력을 띄워 두는 화면의 보기: 칸 안의 토스트를 그 위로 올린다 */
const UNDER_FLOAT = ['today', 'list', 'board']

function Frame({ s }: { s: State }) {
  const { theme } = useTheme()
  const lifted = UNDER_FLOAT.includes(s.init.view ?? '')
  React.useEffect(() => {
    const root = document.documentElement.style
    if (lifted) root.setProperty('--float-top', 'var(--spacing-float-clear)')
    else root.removeProperty('--float-top')
  }, [lifted])
  const Screen = s.init.view ? SCREEN_VIEWS[s.init.view] : undefined
  const views = s.context?.views
  const slot = React.useMemo(() => (views ? { views, pick: bridge.pickView, choose: bridge.chooseView } : null), [views])
  return (
    <TooltipProvider>
      <ErrorHelp onHelp={(ask) => bridge.errorHelp(ask.text)}>
        {Screen ? (
          <SlotViewsContext value={slot}>
            <React.Suspense fallback={<ScreenLoading />}>
              <Screen route={s.route} active={s.active} />
            </React.Suspense>
          </SlotViewsContext>
        ) : (
          <WindowView view={s.init.view} context={s.context} tick={s.tick} />
        )}
        <Toaster theme={theme} />
      </ErrorHelp>
    </TooltipProvider>
  )
}

function render(next: Partial<State>) {
  if (!state) return
  state = { ...state, ...next }
  root.render(
    <React.StrictMode>
      <Frame s={state} />
    </React.StrictMode>,
  )
}

const routeOf = (r: unknown, view: string | null): Route => {
  const o = (r ?? {}) as Route
  return typeof o.screen === 'string' ? o : ({ screen: view ?? 'today' } as Route)
}

bridge.connect({
  init: (m) => {
    setFrameLang(m.lang)
    document.documentElement.lang = m.lang
    pinTheme(m.theme)
    followWorkspace(m.context?.workspace ?? null)
    const route = routeOf(m.route, m.view)
    followRoute(route)
    state = { init: m, context: m.context, route, active: m.active ?? true, tick: state?.tick ?? 0 }
    render({})
  },
  context: (c) => {
    followWorkspace(c.workspace ?? null)
    render({ context: c })
  },
  theme: pinTheme,
  event: (e) => {
    serverEvent(e)
    // 화면 보기는 자기 훅이 이벤트를 듣는다. 목록 · 보드만 다시 부르고, 대화 글이 흐르는 동안은 부르지 않는다
    if (state && !SCREEN_VIEWS[state.init.view ?? ''] && ((e as ServerEvent).kind !== 'chat' || changesLive(e as ServerEvent))) render({ tick: state.tick + 1 })
  },
  tick: () => render({ tick: (state?.tick ?? 0) + 1 }),
  route: (r) => {
    const route = routeOf(r, state?.init.view ?? null)
    followRoute(route)
    render({ route })
  },
  active: (active) => render({ active }),
  tour: followTour,
  command: (name) => {
    if (isScreenCommand(name)) queueCommand(name)
  },
})
