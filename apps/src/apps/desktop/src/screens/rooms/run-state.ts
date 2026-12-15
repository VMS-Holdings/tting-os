// 문구 없이 쓰는 Run 상태 판정
import type { RunState } from '../../api-types'

export const runLive = (s: RunState) => s === 'queued' || s === 'planning' || s === 'working'
