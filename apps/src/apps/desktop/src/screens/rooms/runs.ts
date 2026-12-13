// Run 상태 → 점 색 · 이름, Run A/B/C 이름표
import type { Tone } from '@tting-os/ui'
import type { Run, RunState } from '../../api-types'
import { type MsgKey, t } from '../../i18n'

export const runTone = (s: RunState): Tone =>
  s === 'planning' || s === 'working' ? 'accent' : s === 'waiting' ? 'warn' : s === 'done' ? 'ok' : s === 'failed' ? 'danger' : 'idle'

export const runLive = (s: RunState) => s === 'queued' || s === 'planning' || s === 'working'

export const runStateLabel = (s: RunState) => t(`chat.run_${s}` as MsgKey)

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

/** 목록 칸 묶음 */
export type RunGroup = 'live' | 'check' | 'done' | 'stopped'
export function runGroup(r: Run): RunGroup {
  if (runLive(r.state)) return 'live'
  if (r.state === 'waiting' || r.pending_result || r.questions.length > 0) return r.state === 'stopped' || r.state === 'failed' ? 'stopped' : 'check'
  if (r.state === 'done') return 'done'
  return 'stopped'
}

/** 같은 세션에서 계속할 수 있는 상태 */
export const canRestart = (s: RunState) => s === 'stopped' || s === 'failed' || s === 'done'
export const canRestartSession = (r: Run) => (r.state === 'planning' || r.state === 'working' || r.state === 'waiting') && !!r.session_id

export const groupKey = (g: RunGroup) => `chat.group_${g}` as MsgKey
