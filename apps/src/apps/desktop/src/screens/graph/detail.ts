// 지식 한 건의 화면 계산 (문구를 쓰지 않는 순수 함수)
import type { Tone } from '@tting-task-manager/ui'
import type { EntityStatement, KnowledgeChange, KnowledgeWork, NodeDetail, RunState } from '../../api-types'
import { runTone } from '../rooms/run-state'

const TASK_TONE: Record<string, Tone> = { in_progress: 'warn', in_review: 'ok', done: 'done' }

export const workTone = (w: KnowledgeWork): Tone => (w.kind === 'run' ? runTone((w.state ?? 'stopped') as RunState) : (TASK_TONE[w.state ?? ''] ?? 'idle'))

/** 「바뀐 것」 한 줄의 아랫줄: 왜 · 만든 작업 · 근거 */
export function changeDetail(c: KnowledgeChange, works: KnowledgeWork[], label: (w: KnowledgeWork) => string): string {
  const work = c.work === null ? undefined : works[c.work]
  return [c.why, work ? label(work) : null, c.source].filter(Boolean).join(' · ')
}

/** 위 구획이 이미 보인 머리말 키 */
const SHOWN = new Set(['community', 'change', 'sources', 'relations', 'aliases'])

/** 온톨로지 메타에 보일 머리말 줄. 묶음 값은 JSON 한 줄로 편다 */
export function metaRows(meta: NodeDetail['meta']): [string, unknown][] {
  return Object.entries(meta)
    .filter(([k, v]) => !SHOWN.has(k) && v !== null && v !== undefined)
    .map(([k, v]) => [k, typeof v === 'object' ? JSON.stringify(v) : v])
}

/** 사람이 읽는 할 일 번호(`#T12`)만 보인다. 내부 id 가 그대로 온 것은 감춘다 */
export const workRef = (task: string | null): string | null => (task && !/^#?[0-9A-Za-z]{20,}$/.test(task) ? task : null)

export function workTitle(w: KnowledgeWork, label: string): string {
  if (!label) return w.title
  return `${label}${w.kind === 'run' ? ' · ' : ' '}${w.title}`
}

export const statementCount = (d: Pick<NodeDetail, 'statements'>): number => (d.statements ?? []).reduce((n, g) => n + g.items.length, 0)

/** 지식 한 줄에 붙일 꼬리표가 필요한 이어짐. 「무엇에 관한 것」은 기본이라 붙이지 않는다 */
export const roleTag = (role: EntityStatement['role']): 'applies_to' | 'decided' | 'requested' | null =>
  role === 'applies_to' ? 'applies_to' : role === 'decided_by' ? 'decided' : role === 'requested_by' ? 'requested' : null

/** 「바로 이웃」에 보일 것. 엔티티는 위에서 이미 보인 지식 · 속한 곳 · 포함하는 것을 뺀다 */
export function otherNeighbors(d: Pick<NodeDetail, 'neighbors' | 'statements' | 'unsettled' | 'parts' | 'part_of'>): NodeDetail['neighbors'] {
  const groups = [...(d.statements ?? []), ...(d.unsettled ?? [])]
  const shown = new Set([...groups.flatMap((g) => g.items.map((s) => s.key)), ...(d.parts ?? []).map((e) => e.key), ...(d.part_of ?? []).map((e) => e.key)])
  return d.neighbors.filter((n) => !shown.has(n.key))
}
