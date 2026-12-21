// 작업 현황 목록의 계산 (화면 없이 시험한다)
import type { LiveItem } from '../../api-types'
import { dayOf } from '../../i18n'

export interface WorkRow {
  key: string
  item: LiveItem
}

/** 상태가 바뀌어도 같은 일이면 같은 열쇠다: 승인한 대화가 도는 중으로 옮겨 가도 고른 채로 있다 */
export function keyed(items: LiveItem[]): WorkRow[] {
  const used = new Set<string>()
  return items.map((item) => {
    const base = item.run ?? item.session ?? item.job ?? `${item.kind}:${item.title}`
    let key = base
    for (let n = 2; used.has(key); n++) key = `${base}:${n}`
    used.add(key)
    return { key, item }
  })
}

/** 본 것은 끝난 날마다 묶는다 (새것부터) */
export function seenByDay(rows: WorkRow[]): { day: string; rows: WorkRow[] }[] {
  const by = new Map<string, WorkRow[]>()
  for (const r of rows) {
    const day = dayOf(r.item.finished_at ?? r.item.at)
    by.set(day, [...(by.get(day) ?? []), r])
  }
  return [...by.entries()].sort((a, b) => b[0].localeCompare(a[0])).map(([day, list]) => ({ day, rows: list }))
}

export function dayBefore(day: string): string {
  const [y, m, d] = day.split('-').map(Number)
  return dayOf(new Date(y!, m! - 1, d! - 1).toISOString())
}
