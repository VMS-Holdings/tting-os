// 떠 있는 입력의 상태. 입력은 셸이 한 번만 그리고(FloatInput), 화면은 여기에 자기 사정만 알린다:
// 방 화면은 「보낼 곳」(지금 방)을, Explorer 는 새 할 일이 들어갈 폴더를, 대화 화면은 고를 수 있는 방 목록을.
import * as React from 'react'
import type { Item, Session } from '../api-types'
import type { ComposerDraft } from '../screens/today/TaskComposer'
import { go, peekRoute, type Route, type ScreenId } from './nav'

/** 입력이 늘 떠 있는 화면. 그 밖의 화면은 N · 「새 할 일」로 불러낸다 */
export const FLOAT_SCREENS: readonly ScreenId[] = ['today', 'tasks', 'rooms', 'explorer']

/** 새 할 일 입력에서 정한 것. `body` 는 적은 글 전부 (첫 줄이 제목) */
export type NewTask = ComposerDraft & { body?: string }

/** 방의 대화: 입력이 그 방에 보낸다 */
export interface RoomTarget {
  /** 보내지 않은 글을 남겨 둘 자리 (방마다 하나) */
  key: string
  label: string
  placeholder: string
  busy: boolean
  /** 모델 고르기 (방이 아직 없으면 null) */
  session: Session | null
  models: string[] | undefined
  send: (text: string) => void
  stop?: () => void
  onModelChanged?: () => void
  /** 보낼 곳을 「새 할 일」로 바꾼다 (없으면 같은 화면에서 방 선택을 푼다) */
  toNew?: () => void
}

/** 새 할 일이 들어갈 곳 (Explorer 의 지금 보는 폴더) */
export interface FloatPlace {
  /** 폴더 이름. workspace 맨 위면 빈 글 */
  label: string
  project: string | null
  create: (draft: NewTask) => Promise<Item | undefined>
}

/** 보낼 곳으로 고를 수 있는 방 (대화 화면) */
export interface RoomChoice {
  key: string
  label: string
  route: Route
}

interface State {
  room: RoomTarget | null
  place: FloatPlace | null
  rooms: RoomChoice[]
  /** 늘 떠 있지 않은 화면에서 불러냈다 */
  summoned: boolean
  /** 커서를 둘 차례. `new`: 새 할 일 입력이 되면 둔다 */
  focus: 'new' | null
}

let state: State = { room: null, place: null, rooms: [], summoned: false, focus: null }
const subs = new Set<() => void>()
const set = (patch: Partial<State>) => {
  state = { ...state, ...patch }
  subs.forEach((f) => f())
}
const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export const useFloat = (): State => React.useSyncExternalStore(subscribe, () => state)

/** 새 할 일: 방이 열려 있으면 보낼 곳을 새 할 일로 바꾸고(방 선택을 푼다), 입력에 커서를 둔다. 늘 떠 있지 않은 화면이면 불러낸다 */
export function startNewTask(): void {
  const at = peekRoute()
  if (state.room?.toNew) state.room.toNew()
  else if (state.room || at.task || at.session) go({ screen: at.screen })
  set({ summoned: !FLOAT_SCREENS.includes(at.screen), focus: 'new' })
}

export const closeFloat = (): void => {
  if (state.summoned || state.focus) set({ summoned: false, focus: null })
}
export const focusDone = (): void => set({ focus: null })

type Slot = 'room' | 'place'
const owners: Record<Slot, object | null> = { room: null, place: null }

/** `value` 는 보이는 것이 바뀔 때만 새 객체다. 여러 화면이 살아 있어도 보이는 화면 하나만 자리를 갖는다 */
function useSlot<K extends Slot>(slot: K, value: State[K]): void {
  const me = React.useRef({})
  const drop = () => {
    if (owners[slot] !== me.current) return
    owners[slot] = null
    set({ [slot]: null } as Partial<State>)
  }
  React.useLayoutEffect(() => {
    if (!value) return drop()
    owners[slot] = me.current
    set({ [slot]: value } as Partial<State>)
  }, [value])
  React.useLayoutEffect(() => drop, [])
}

/** 이 화면의 방이 「보낼 곳」이다. `null` 이면 내린다 */
export function useRoomTarget(room: RoomTarget | null): void {
  const live = React.useRef(room)
  live.current = room
  const shown = room && JSON.stringify([room.key, room.label, room.placeholder, room.busy, room.session?.id, room.session?.model, room.session?.turns, room.models, !!room.stop, !!room.toNew])
  const stable = React.useMemo<RoomTarget | null>(
    () =>
      room && {
        ...room,
        send: (text) => live.current?.send(text),
        stop: room.stop ? () => live.current?.stop?.() : undefined,
        onModelChanged: () => live.current?.onModelChanged?.(),
        toNew: room.toNew ? () => live.current?.toNew?.() : undefined,
      },
    [shown],
  )
  useSlot('room', stable)
}

/** 새 할 일이 이 화면의 지금 자리에 들어간다. `null` 이면 내린다 */
export function useFloatPlace(place: FloatPlace | null): void {
  const live = React.useRef(place)
  live.current = place
  const shown = place && `${place.label}\u0000${place.project ?? ''}`
  const stable = React.useMemo<FloatPlace | null>(() => place && { ...place, create: (d) => (live.current ? live.current.create(d) : Promise.resolve(undefined)) }, [shown])
  useSlot('place', stable)
}

/** 보낼 곳 메뉴에 보일 방들. `null` 이면 내린다 */
export function useRoomChoices(rooms: RoomChoice[] | null): void {
  const key = JSON.stringify(rooms)
  React.useEffect(() => {
    if (!rooms) return
    set({ rooms })
    return () => set({ rooms: [] })
  }, [key])
}

/** 셸 안: 방의 대화 입력을 떠 있는 입력이 맡는다 (빠른 대화 창처럼 셸이 없는 곳에서는 제자리에 그린다) */
export const FloatHost = React.createContext(false)
