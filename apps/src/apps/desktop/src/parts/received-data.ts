// Task MCP 로 받은 것을 묶는다: 내가 확인할 것 · AI 가 아직 판정하지 않은 것 · 정해진 것
import type { ReceivedItem } from '../api-types'

/** 보이는 순서. `unsure` 묶음의 수가 연결 줄의 「확인할 것 N개」와 같은 기준이다 */
export const RECEIVED_GROUPS = ['unsure', 'pending', 'settled'] as const
export type ReceivedGroup = (typeof RECEIVED_GROUPS)[number]

const groupOf = (v: ReceivedItem['verdict']): ReceivedGroup => (v === 'unsure' || v === 'pending' ? v : 'settled')

/** 받은 순서를 지키며 묶는다. 빈 묶음은 내지 않는다 */
export function receivedGroups<T extends Pick<ReceivedItem, 'verdict'>>(items: T[]): { key: ReceivedGroup; items: T[] }[] {
  return RECEIVED_GROUPS.map((key) => ({ key, items: items.filter((r) => groupOf(r.verdict) === key) })).filter((g) => g.items.length > 0)
}
