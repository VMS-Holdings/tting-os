// People 연결 날짜 축의 계산 (화면 없이 시험한다).
import type { Connection } from '../api-types'

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const DAY_MS = 86_400_000
const parseDay = (d: string) => new Date(`${d}T00:00:00`)
export const dayDiff = (a: string, b: string) => Math.round((parseDay(b).getTime() - parseDay(a).getTime()) / DAY_MS)

export function daysBetween(from: string, to: string): string[] {
  const out: string[] = []
  for (let d = parseDay(from); ymd(d) <= to; d = new Date(d.getTime() + DAY_MS)) out.push(ymd(d))
  return out
}

/**
 * `focus` 의 연결을 날짜마다 사람으로 모은다. 나를 보면 나를 뺀 모두, 다른 사람을 보면 그 사람과 같이 닿은 사람(없으면 그 사람).
 */
export function connectionMarks(items: Connection[], focus: string, focusIsMe: boolean): Map<string, Map<string, Connection[]>> {
  const days = new Map<string, Map<string, Connection[]>>()
  for (const c of items) {
    if (!focusIsMe && !c.handles.includes(focus)) continue
    const others = c.handles.filter((h) => h !== focus)
    const who = others.length ? others : focusIsMe ? [] : [focus]
    for (const h of who) {
      const day = days.get(c.date) ?? new Map<string, Connection[]>()
      day.set(h, [...(day.get(h) ?? []), c])
      days.set(c.date, day)
    }
  }
  return days
}

/** 사람마다 오늘까지 가장 최근 연결 날짜 */
export function lastContacts(items: Connection[], today: string): Map<string, string> {
  const out = new Map<string, string>()
  for (const c of items) {
    if (c.date > today) continue
    for (const h of c.handles) if ((out.get(h) ?? '') < c.date) out.set(h, c.date)
  }
  return out
}
