// 할 일이 보이는 칸. 저장된 상태는 그대로 두고, 승인 · 결과 확인을 기다리는 동안만 「검토」에 보인다.
// 기다림은 엔진 메모리에 있어 답하거나 멈추거나 앱이 꺼지면 사라지고, 그러면 저장된 상태의 자리로 돌아간다. 칸 · 묶음 · 개수는 모두 이것으로 정한다.
import type { LiveTask, TaskStatus } from '../api-types'

/** 내 승인이나 결과 확인을 기다리는 할 일 번호 (서버 `runs.live` 의 `review`) */
export type Waits = ReadonlySet<string>
export const NO_WAITS: Waits = new Set()
export const waitingTasks = (items: LiveTask[] | undefined): Waits => new Set((items ?? []).flatMap((l) => (l.ref && l.review ? [l.ref] : [])))

type Stored = TaskStatus | null | undefined

const closed = (s: Stored) => s === 'done' || s === 'canceled'

export const shownStatus = <S extends Stored>(stored: S, waits: boolean): S | 'in_review' => (waits && !closed(stored) ? 'in_review' : stored)

export const shownOf = (item: { ref: string; status: TaskStatus | null }, waits: Waits) => shownStatus(item.status, waits.has(item.ref))

/** 보이는 칸이 `at` 인 할 일을 `to` 로 옮길 때 할 일. `held`: 저장해도 기다림이 끝날 때까지 「검토」에 남으니 그렇다고 말한다 */
export interface Move {
  save: boolean
  held: boolean
}
export function planMove(stored: Stored, waits: boolean, to: TaskStatus): Move | null {
  if (to === shownStatus(stored, waits)) return null
  return { save: to !== stored, held: shownStatus(to, waits) !== to }
}
