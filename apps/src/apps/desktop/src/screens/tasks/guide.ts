// 할 일이 하나도 없을 때 무엇을 보일지: 연결한 계정들이 어디까지 왔는지로 정한다.
import type { TaskMcp } from '../../api-types'

/** 켰지만 볼 파일을 찾지 못했다 */
export const noFiles = (row: TaskMcp): boolean => row.enabled && row.files === 0

export type GuideState = 'connect' | 'reading' | 'failed' | 'elsewhere' | 'none'

export function guideState(rows: TaskMcp[]): GuideState {
  const on = rows.filter((r) => r.enabled && !noFiles(r))
  if (!on.length) return 'connect'
  if (on.some((r) => !r.last)) return 'reading'
  if (on.some((r) => r.open > 0)) return 'elsewhere'
  return on.every((r) => r.last?.error) ? 'failed' : 'none'
}
