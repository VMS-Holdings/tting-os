// 바탕화면 셸의 상태: 화면 형태, 열린 창, 위젯 자리. 이 컴퓨터의 localStorage 에만 둔다.
import * as React from 'react'
import { fixtureMode } from '../../api'
import type { ScreenId } from '../nav'
import type { Placed } from './grid'
import { type Area, closed, fronted, opened, patched, type Win } from './windows'

export type ShellMode = 'classic' | 'desktop'
export type WidgetId = 'clock' | 'turn' | 'todo' | 'agenda' | 'chart' | 'usage' | 'ga' | 'meeting' | 'sync'

interface State {
  mode: ShellMode
  wins: Win[]
  widgets: Placed<WidgetId>[]
  /** 시작 안내를 아직 닫지 않았다 */
  welcome: boolean
}

const KEY = 'tting-os.os-shell'
/** 자리를 아직 정하지 않은 위젯. 격자가 빈 칸에 놓는다 */
const UNPLACED = -1

export const WIDGET_SIZE: Record<WidgetId, { w: number; h: number }> = { todo: { w: 2, h: 2 }, turn: { w: 2, h: 1 }, agenda: { w: 2, h: 1 }, clock: { w: 1, h: 1 }, chart: { w: 2, h: 1 }, usage: { w: 2, h: 1 }, ga: { w: 3, h: 2 }, meeting: { w: 2, h: 2 }, sync: { w: 2, h: 1 } }
/** 시연용 위젯. 고정 자료 모드에서만 나온다 */
const DEMO_IDS: ReadonlySet<string> = new Set(['ga', 'meeting', 'sync'])
export const WIDGET_IDS = (Object.keys(WIDGET_SIZE) as WidgetId[]).filter((id) => fixtureMode || !DEMO_IDS.has(id))

const unplaced = (id: WidgetId): Placed<WidgetId> => ({ id, x: UNPLACED, y: UNPLACED, ...WIDGET_SIZE[id] })
const DEFAULT_WIDGETS: Placed<WidgetId>[] = WIDGET_IDS.map(unplaced)

const isMode = (v: unknown): v is ShellMode => v === 'classic' || v === 'desktop'

function load(): State {
  const fresh: State = { mode: 'classic', wins: [], widgets: DEFAULT_WIDGETS, welcome: true }
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return fresh
    const s = JSON.parse(raw) as Partial<State>
    return {
      mode: isMode(s.mode) ? s.mode : fresh.mode,
      wins: Array.isArray(s.wins) ? s.wins : fresh.wins,
      widgets: Array.isArray(s.widgets) ? s.widgets : fresh.widgets,
      welcome: s.welcome !== false,
    }
  } catch {
    /* 저장된 값을 못 읽으면 기본값으로 시작한다 */
    return fresh
  }
}

let state = load()
// 주소 ?shell= 로 고정하면(촬영 · 시험) 저장된 값을 따르지 않는다
const pinned = new URLSearchParams(location.search).get('shell')
if (isMode(pinned)) state = { ...state, mode: pinned }

const subs = new Set<() => void>()

function set(next: State): void {
  state = next
  try {
    localStorage.setItem(KEY, JSON.stringify(state))
  } catch {
    /* 저장 못 해도 이번 실행에는 기억한다 */
  }
  subs.forEach((f) => f())
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export const useOs = (): State => React.useSyncExternalStore(subscribe, () => state)
export const useShellMode = (): ShellMode => useOs().mode
export const peekShellMode = (): ShellMode => state.mode
export const peekWins = (): Win[] => state.wins

export const setShellMode = (mode: ShellMode): void => set({ ...state, mode })
export const openWin = (id: ScreenId, area: Area): void => set({ ...state, wins: opened(state.wins, id, area) })
export const frontWin = (id: ScreenId): void => set({ ...state, wins: fronted(state.wins, id) })
export const closeWin = (id: ScreenId): void => set({ ...state, wins: closed(state.wins, id) })
export const patchWin = (id: ScreenId, patch: Partial<Omit<Win, 'id'>>): void => set({ ...state, wins: patched(state.wins, id, patch) })
/** 저장해 둔 창 가운데 지금은 없는 창을 버린다 */
export function pruneWins(keep: (id: string) => boolean): void {
  if (state.wins.some((w) => !keep(w.id))) set({ ...state, wins: state.wins.filter((w) => keep(w.id)) })
}
export const hideAllWins = (): void => set({ ...state, wins: state.wins.map((w) => ({ ...w, min: true })) })
export const setWidgets = (widgets: Placed<WidgetId>[]): void => set({ ...state, widgets })
export const toggleWidget = (id: WidgetId): void =>
  setWidgets(state.widgets.some((w) => w.id === id) ? state.widgets.filter((w) => w.id !== id) : [...state.widgets, unplaced(id)])
export const showWidget = (id: WidgetId): void => {
  if (!state.widgets.some((w) => w.id === id)) setWidgets([...state.widgets, unplaced(id)])
}
export const closeWelcome = (): void => set({ ...state, welcome: false })
