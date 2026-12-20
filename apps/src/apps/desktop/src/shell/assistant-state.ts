// AI 비서의 지금 모습. 셸이 한 번만 그리고(Assistant), side navigation 의 AI 비서 줄이 누른 시간을 같이 읽는다.
import * as React from 'react'
import type { AssistantMoodId } from '../api-types'
import { type HoldTimes, phaseAt } from './hold'

/** idle: 나와 있지 않다 · called: 막 나와 부른 것을 알린다 · form: 글로 시킬 말을 받는다 · voice: 말로 시킬 말을 듣는다 */
export type AssistantMode = 'idle' | 'called' | 'form' | 'voice'

interface State {
  mode: AssistantMode
  heldMs: number
  /** 이번에 불러서 나눈 대화 (일반 대화 하나). 첫 말을 보낼 때 생긴다 */
  session: string | null
  /** 말풍선이 정한 캐릭터의 모습 (생각 · 말하기 · 듣기). 바탕화면의 캐릭터도 이것을 따른다 */
  mood: AssistantMoodId
}

/** 「불러 보기」로 나온 비서가 글 입력으로 바뀌기까지 */
const PREVIEW_MS = 1400

let state: State = { mode: 'idle', heldMs: 0, session: null, mood: 'idle' }
let times: HoldTimes = { showMs: 3000, voiceMs: 3000 }
let preview = 0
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

/** 값이 바뀔 때만 다시 그리게 칸 하나씩 읽는다 (누르는 동안 `heldMs` 는 화면이 그려질 때마다 바뀐다) */
export const useAssistantMode = (): AssistantMode => React.useSyncExternalStore(subscribe, () => state.mode)
export const useAssistantSession = (): string | null => React.useSyncExternalStore(subscribe, () => state.session)
export const useHeldMs = (): number => React.useSyncExternalStore(subscribe, () => state.heldMs)
export const useAssistantMood = (): AssistantMoodId => React.useSyncExternalStore(subscribe, () => state.mood)
export const peekMode = (): AssistantMode => state.mode

export function setHoldTimes(t: HoldTimes): void {
  times = t
}
export const getHoldTimes = (): HoldTimes => times

export function held(ms: number): void {
  if (state.mode !== 'idle' && state.mode !== 'called') return
  const phase = phaseAt(ms, times)
  // 떨리기 전에는 아무것도 바꾸지 않는다: ⌘K 같은 평소 단축키에 화면이 다시 그려지지 않게
  if (phase === 'none') return
  if (phase === 'voice') set({ mode: 'voice', heldMs: 0 })
  else set({ mode: phase === 'called' ? 'called' : state.mode, heldMs: ms })
}

export function released(): void {
  if (state.heldMs || state.mode === 'called') set({ heldMs: 0, mode: state.mode === 'called' ? 'form' : state.mode })
}

export function interrupted(): void {
  if (state.heldMs || state.mode === 'called') set({ heldMs: 0, mode: state.mode === 'called' ? 'idle' : state.mode })
}

export function dismiss(): void {
  clearTimeout(preview)
  set({ mode: 'idle', heldMs: 0, session: null, mood: 'idle' })
}

export function summon(): void {
  clearTimeout(preview)
  set({ mode: 'called', heldMs: 0, session: null })
  preview = window.setTimeout(() => state.mode === 'called' && set({ mode: 'form' }), PREVIEW_MS)
}

export function setMode(mode: 'form' | 'voice'): void {
  set({ mode, heldMs: 0 })
}

export function setMood(mood: AssistantMoodId): void {
  if (state.mood !== mood) set({ mood })
}

export function talkIn(session: string): void {
  set({ session })
}
