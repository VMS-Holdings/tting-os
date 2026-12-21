// 할 일 · 대화에 붙는 표시의 급한 순서
import type { LiveKind } from '../api-types'

export const LIVE_ORDER: readonly LiveKind[] = ['approval', 'question', 'result', 'interrupted', 'answered', 'working']

/** 가장 급한 표시와 그 개수 (접은 묶음 · 맡긴 일이 있는 대화) */
export function urgent(kinds: readonly (LiveKind | undefined)[]): { kind: LiveKind; n: number } | null {
  const kind = LIVE_ORDER.find((k) => kinds.includes(k))
  return kind ? { kind, n: kinds.filter((k) => k === kind).length } : null
}
