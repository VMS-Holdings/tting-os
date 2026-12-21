// Run 상태 → 점 색 · 이름, Run A/B/C 이름표
import type { Tone } from '@tting-task-manager/ui'
import type { LiveKind, Run, RunState } from '../../api-types'
import { t } from '../../i18n'
import { runLive } from './run-state'

export const runTone = (s: RunState): Tone =>
  s === 'planning' || s === 'working' ? 'warn' : s === 'waiting' ? 'accent' : s === 'done' ? 'done' : s === 'failed' ? 'danger' : 'idle'

export { runLive }

/** 기다리는 Run 은 상태 이름 대신 표시(LiveBadge)가 말한다 */
export const runStateLabel = (s: RunState) => (s === 'waiting' ? undefined : t(`chat.run_${s}`))

/** 할 일 안 순번으로 Run A, B, C … */
export function runLetters(runs: Run[]): Map<string, string> {
  const sorted = [...runs].sort((a, b) => a.started_at.localeCompare(b.started_at))
  const m = new Map<string, string>()
  sorted.forEach((r, i) => {
    const n = i < 26 ? String.fromCharCode(65 + i) : String(i + 1)
    m.set(r.id, n)
  })
  return m
}

export const runTitle = (r: Run) => (r.note ?? r.draft_title ?? r.id).split('\n')[0]!

/** 내 답을 기다리는 표시. 도는 중인 것은 상태 이름이 이미 말한다 */
export const waitingKind = (r: Run): LiveKind | null => (r.live && r.live !== 'working' ? r.live : null)

/** 목록 칸 묶음 */
export type RunGroup = 'live' | 'check' | 'done' | 'stopped'
export function runGroup(r: Run): RunGroup {
  if (waitingKind(r)) return 'check'
  if (runLive(r.state)) return 'live'
  if (r.state === 'done') return 'done'
  return 'stopped'
}

/** 같은 세션에서 계속할 수 있는 상태 */
export const canRestart = (s: RunState) => s === 'stopped' || s === 'failed' || s === 'done'
export const canRestartSession = (r: Run) => (r.state === 'planning' || r.state === 'working' || r.state === 'waiting') && !!r.session_id

export const groupKey = (g: RunGroup) => `chat.group_${g}` as const
