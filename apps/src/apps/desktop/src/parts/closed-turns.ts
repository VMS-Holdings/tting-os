// 이번에 닫은 「끝낼까요?」. 오늘 화면은 보기 칸(iframe) 안이라, 거기서 닫은 것은 셸로 알려 heading 의 수도 같이 준다.
import * as React from 'react'
import type { TurnItem } from '../api-types'

/** 같은 할 일이라도 다시 물으면 다른 줄이다 */
export const turnKey = (i: TurnItem) => `${i.subject}@${i.at ?? ''}`

/** 이번에 닫은 것은 빼고 */
export const openTurns = (items: TurnItem[] | undefined, closed: readonly string[]): TurnItem[] => (items ?? []).filter((i) => !closed.includes(turnKey(i)))

let closed: readonly string[] = []
const subs = new Set<() => void>()
let shell: ((key: string) => void) | null = null

/** 보기 칸 안: 닫은 것을 셸에도 알린다 */
export function closeTurnsViaShell(sink: (key: string) => void): void {
  shell = sink
}

export function closeTurn(key: string): void {
  if (closed.includes(key)) return
  closed = [...closed, key]
  subs.forEach((f) => f())
  shell?.(key)
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}
export const useClosedTurns = (): readonly string[] => React.useSyncExternalStore(subscribe, () => closed)
