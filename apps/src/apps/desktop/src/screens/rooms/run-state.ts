// 문구 없이 쓰는 Run 상태 판정
import type { Tone } from '@tting-task-manager/ui'
import type { RunState } from '../../api-types'

export const runLive = (s: RunState) => s === 'queued' || s === 'planning' || s === 'working'

/** 지우면 멈추는 Run. 내 답을 기다리는 것도 지우면 끝난다 */
export const runStops = (s: RunState) => runLive(s) || s === 'waiting'

export const runTone = (s: RunState): Tone =>
  s === 'planning' || s === 'working' ? 'warn' : s === 'waiting' ? 'accent' : s === 'done' ? 'done' : s === 'failed' ? 'danger' : 'idle'
