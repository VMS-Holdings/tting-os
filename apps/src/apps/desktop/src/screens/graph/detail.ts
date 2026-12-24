// 지식 한 건의 화면 계산 (문구를 쓰지 않는 순수 함수)
import type { Tone } from '@tting-task-manager/ui'
import type { KnowledgeChange, KnowledgeWork, NodeDetail, RunState } from '../../api-types'
import { runTone } from '../rooms/run-state'

const TASK_TONE: Record<string, Tone> = { in_progress: 'warn', in_review: 'ok', done: 'done' }

export const workTone = (w: KnowledgeWork): Tone => (w.kind === 'run' ? runTone((w.state ?? 'stopped') as RunState) : (TASK_TONE[w.state ?? ''] ?? 'idle'))

/** 「바뀐 것」 한 줄의 아랫줄: 왜 · 만든 작업 · 근거 */
export function changeDetail(c: KnowledgeChange, works: KnowledgeWork[], label: (w: KnowledgeWork) => string): string {
  const work = c.work === null ? undefined : works[c.work]
  return [c.why, work ? label(work) : null, c.source].filter(Boolean).join(' · ')
}

/** 위 구획이 이미 보인 머리말 키 */
const SHOWN = new Set(['community', 'changes', 'sources', 'relations'])

/** 온톨로지 메타에 보일 머리말 줄. 묶음 값은 JSON 한 줄로 편다 */
export function metaRows(meta: NodeDetail['meta']): [string, unknown][] {
  return Object.entries(meta)
    .filter(([k, v]) => !SHOWN.has(k) && v !== null && v !== undefined)
    .map(([k, v]) => [k, typeof v === 'object' ? JSON.stringify(v) : v])
}
