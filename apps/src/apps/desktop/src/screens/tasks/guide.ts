// 할 일이 하나도 없을 때 무엇을 보일지: 연결한 계정들이 어디까지 왔는지로 정한다.
import type { TaskMcp } from '../../api-types'

/** 켰지만 볼 링크가 없어 아직 읽지 못한다 */
export const needsLinks = (row: TaskMcp): boolean => row.enabled && row.needs_links && row.links.length === 0

export type GuideState = 'connect' | 'reading' | 'failed' | 'elsewhere' | 'none'

export function guideState(rows: TaskMcp[]): GuideState {
  const on = rows.filter((r) => r.enabled && !needsLinks(r))
  if (!on.length) return 'connect'
  if (on.some((r) => !r.last)) return 'reading'
  if (on.some((r) => r.open > 0)) return 'elsewhere'
  return on.every((r) => r.last?.error) ? 'failed' : 'none'
}
