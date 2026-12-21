// 사용 정보: 연 화면과 창이 앞에 있는지를 서버에 알린다. 모을지 · 보낼지는 서버가 설정(`telemetry.usage`)을 보고 정한다.
import * as React from 'react'
import { type ArgsOf, call } from '../api'
import { isMenu } from '../screens/settings/menus'
import type { Route, ScreenId } from './nav'

/** 이보다 빨리 지나친 화면은 본 것으로 세지 않는다 */
const SETTLE_MS = 300
/** 칸(iframe)에 초점이 있으면 창이 뒤로 가도 `blur` 가 오지 않아 이 간격으로도 본다 */
const FRONT_POLL_MS = 5000

/** 주소에 없는 탭: 할 일의 보기, 메일함. 그 화면이 `useShownTab` 으로 알린다 */
const shown: Partial<Record<ScreenId, string>> = {}
const subs = new Set<() => void>()

export function useShownTab(screen: ScreenId, tab: string): void {
  React.useEffect(() => {
    shown[screen] = tab
    subs.forEach((f) => f())
  }, [screen, tab])
}

function tabOf(r: Route, tab?: string): string | undefined {
  switch (r.screen) {
    case 'tasks':
    case 'mail':
      return tab
    case 'rooms':
      return r.out ? 'output' : undefined
    case 'market':
      return r.key ? 'item' : (r.tab ?? 'home')
    case 'trigger':
      return r.tab ?? 'watch'
    case 'settings':
      return isMenu(r.tab) ? r.tab : 'appearance'
    case 'explorer':
    case 'help':
      return r.tab
    default:
      return undefined
  }
}

/** `/tasks/board`. 화면과 탭만 담는다: 할 일 · 대화 · 폴더 · 노트의 id 와 이름은 넣지 않는다 */
export function pathOf(r: Route, tab?: string): string {
  const t = tabOf(r, tab)
  return t && /^[a-z][a-z-]*$/.test(t) ? `/${r.screen}/${t}` : `/${r.screen}`
}

type Tell = 'usage.view' | 'usage.front' | 'usage.track'
const tell = <M extends Tell>(method: M, args: ArgsOf<M>) => void call(method, args).catch((e: unknown) => console.debug(`[${method}]`, e))

/** 다른 RPC 를 부르지 않아 서버가 모르는 기능 */
export const track = (name: ArgsOf<'usage.track'>['name']) => tell('usage.track', { name })

export function useUsageScreen(route: Route): void {
  const tab = React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => subs.delete(f)
    },
    () => shown[route.screen],
  )
  const path = pathOf(route, tab)
  // 같은 화면에서 다른 할 일 · 대화를 열면 새로 본 것이다
  const opened = [route.task, route.session, route.key].join(' ')
  React.useEffect(() => {
    const h = setTimeout(() => tell('usage.view', { path }), SETTLE_MS)
    return () => clearTimeout(h)
  }, [path, opened])

  React.useEffect(() => {
    let front: boolean | null = null
    const check = () => {
      const on = document.visibilityState === 'visible' && document.hasFocus()
      if (on !== front) tell('usage.front', { on: (front = on) })
    }
    // 칸으로 초점이 옮겨 가는 중에는 잠깐 창에 초점이 없는 것으로 보인다
    const soon = () => setTimeout(check, 0)
    check()
    const h = setInterval(check, FRONT_POLL_MS)
    window.addEventListener('focus', check)
    window.addEventListener('blur', soon)
    document.addEventListener('visibilitychange', check)
    return () => {
      clearInterval(h)
      window.removeEventListener('focus', check)
      window.removeEventListener('blur', soon)
      document.removeEventListener('visibilitychange', check)
    }
  }, [])
}
