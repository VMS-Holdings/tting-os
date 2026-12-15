// 기한: 지났는지 · 빨리 고르는 날짜들
import type { Item } from '../api-types'

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

export const localToday = () => ymd(new Date())

/** 기한이 어제까지이고 끝나지 않은 할 일. 오늘이 기한인 것은 지난 것이 아니다 */
export const isOverdue = (i: Pick<Item, 'due' | 'status'>, today = localToday()): boolean => !!i.due && i.due < today && i.status !== 'done' && i.status !== 'canceled'

type DueChoice = 'today' | 'tomorrow' | 'friday' | 'monday'

/** 오늘 · 내일 · 이번 주 금요일 · 다음 주 월요일 (같은 날은 앞의 것만) */
export function dueChoices(now = new Date()): { id: DueChoice; date: string }[] {
  const at = (offset: number) => ymd(new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset))
  const dow = now.getDay()
  const all: [DueChoice, number][] = [
    ['today', 0],
    ['tomorrow', 1],
    ['friday', (5 - dow + 7) % 7],
    ['monday', (1 - dow + 7) % 7 || 7],
  ]
  return all.filter(([, n], i) => all.findIndex(([, m]) => m === n) === i).map(([id, n]) => ({ id, date: at(n) }))
}
