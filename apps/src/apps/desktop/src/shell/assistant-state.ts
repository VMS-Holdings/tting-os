// AI 비서의 지금 모습. 셸이 한 번만 그리고(Assistant), 바탕화면 비서 창(DeskPanel)도 같은 것을 쓴다.
import * as React from 'react'
import type { AssistantMoodId } from '../api-types'
import { track } from './usage'

/** idle: 나와 있지 않다 · form: 글로 시킬 말을 받는다 · voice: 말로 시킬 말을 듣는다 */
export type AssistantMode = 'idle' | 'form' | 'voice'

interface State {
  mode: AssistantMode
  /** 이번에 불러서 나눈 대화 (일반 대화 하나). 첫 말을 보낼 때 생긴다 */
  session: string | null
  /** 말풍선이 정한 캐릭터의 모습 (불림 · 생각 · 말하기 · 듣기). 바탕화면의 캐릭터도 이것을 따른다 */
  mood: AssistantMoodId
}

let state: State = { mode: 'idle', session: null, mood: 'idle' }
let callOn = true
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

/** 값이 바뀔 때만 다시 그리게 칸 하나씩 읽는다 */
export const useAssistantMode = (): AssistantMode => React.useSyncExternalStore(subscribe, () => state.mode)
export const useAssistantSession = (): string | null => React.useSyncExternalStore(subscribe, () => state.session)
export const useAssistantMood = (): AssistantMoodId => React.useSyncExternalStore(subscribe, () => state.mood)
export const peekMode = (): AssistantMode => state.mode

/** 설정 「⌘ · Ctrl 두 번 눌러 부르기」 */
export function setCallOn(on: boolean): void {
  callOn = on
}
export const isCallOn = (): boolean => callOn

/** 부르면 바로 글로 시킨다. 이미 나와 있으면 그대로 둔다 */
export function summon(): void {
  if (state.mode !== 'idle') return
  set({ mode: 'form', session: null })
  track('summon_assistant')
}

export function dismiss(): void {
  set({ mode: 'idle', session: null, mood: 'idle' })
}

export function setMode(mode: 'form' | 'voice'): void {
  set({ mode })
  if (mode === 'voice') track('start_voice')
}

export function setMood(mood: AssistantMoodId): void {
  if (state.mood !== mood) set({ mood })
}

export function talkIn(session: string): void {
  set({ session })
}
