// 할 일 화면 거르기: 셸(탭 수 · 주제)과 보기 칸(목록 · 보드)이 같은 규칙을 쓴다.
import { TASK_STATUSES, type Item, type TaskStatus } from '../../api-types'
import { belongsTo } from '../../parts/people'
import { projectName } from '../../parts/task-source'

/** Today 의 「요청 N」이 여는 거르기 (`#/tasks?tab=requests`) */
export const REQUESTS = 'requests'

export type TaskTab = 'all' | TaskStatus

export const DUE_FILTERS = ['overdue', 'today', 'week', 'none'] as const
export type DueFilter = (typeof DUE_FILTERS)[number]
export const dueFilterOf = (v: unknown): DueFilter | null => DUE_FILTERS.find((d) => d === v) ?? null

export interface TaskFilter {
  q?: string
  topic?: string | null
  /** 담당자 handle. `me` 는 담당이 빈 할 일을 누구 것으로 볼지 */
  assignee?: string | null
  me?: string | null
  due?: DueFilter | null
  project?: string | null
}

export const topicOf = (i: Item) => (typeof i.meta.topic === 'string' && i.meta.topic ? i.meta.topic : null)

export const projectOf = (i: Item) => projectName(i.project, i.workspace)

export const visibleTasks = (items: Item[]) => items.filter((i) => i.status !== 'canceled')

export const tabOf = (v: unknown): TaskTab => (v === 'all' ? 'all' : (TASK_STATUSES.find((c) => c === v) ?? 'all'))

/** 그 주의 일요일 (`YYYY-MM-DD`) */
export function weekEnd(today: string): string {
  const d = new Date(`${today}T00:00:00`)
  d.setDate(d.getDate() + ((7 - d.getDay()) % 7))
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

/** 지남은 끝나지 않은 것만, 이번 주는 오늘부터 일요일까지 */
export function dueMatches(i: Item, due: DueFilter, today: string): boolean {
  if (due === 'none') return !i.due
  if (!i.due) return false
  if (due === 'overdue') return i.due < today && i.status !== 'done'
  if (due === 'today') return i.due === today
  return i.due >= today && i.due <= weekEnd(today)
}

const localToday = () => {
  const d = new Date()
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

/** 상태를 뺀 거르기를 모두 지난 것. 탭 수는 이것으로 센다 */
export function matchTasks(items: Item[], f: TaskFilter, today = localToday()): Item[] {
  const needle = (f.q ?? '').trim().toLowerCase()
  return items.filter(
    (i) =>
      (!f.topic || topicOf(i) === f.topic) &&
      (!f.assignee || belongsTo(i, f.assignee, f.me ?? null)) &&
      (!f.due || dueMatches(i, f.due, today)) &&
      (!f.project || projectOf(i) === f.project) &&
      (!needle || (i.title ?? '').toLowerCase().includes(needle) || (i.body ?? '').toLowerCase().includes(needle) || i.ref.toLowerCase().includes(needle)),
  )
}

export const inTab = (items: Item[], tab: TaskTab) => (tab === 'all' ? items : items.filter((i) => i.status === tab))
