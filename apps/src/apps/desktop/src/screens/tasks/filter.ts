// 할 일 화면 거르기: 셸(탭 수 · 주제)과 보기 칸(목록 · 보드)이 같은 규칙을 쓴다.
import { TASK_STATUSES, type Item, type TaskStatus } from '../../api-types'

/** Today 의 「요청 N」이 여는 거르기 (`#/tasks?tab=requests`) */
export const REQUESTS = 'requests'

export type TaskTab = 'all' | TaskStatus

export const topicOf = (i: Item) => (typeof i.meta.topic === 'string' && i.meta.topic ? i.meta.topic : null)

export const visibleTasks = (items: Item[]) => items.filter((i) => i.status !== 'canceled')

export const tabOf = (v: unknown): TaskTab => (v === 'all' ? 'all' : (TASK_STATUSES.find((c) => c === v) ?? 'all'))

/** 주제 · 검색어로 거른 것. 탭 수는 이것으로 센다 */
export function matchTasks(items: Item[], q: string, topic: string | null): Item[] {
  const needle = q.trim().toLowerCase()
  return items.filter(
    (i) =>
      (!topic || topicOf(i) === topic) &&
      (!needle || (i.title ?? '').toLowerCase().includes(needle) || (i.body ?? '').toLowerCase().includes(needle) || i.ref.toLowerCase().includes(needle)),
  )
}

export const inTab = (items: Item[], tab: TaskTab) => (tab === 'all' ? items : items.filter((i) => i.status === tab))
