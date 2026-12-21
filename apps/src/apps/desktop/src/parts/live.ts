// 할 일(없으면 대화)에 지금 붙는 표시: 승인 대기 · 질문 대기 · 결과 확인 · 끊김 · 답 옴 · 작업 중. 모든 화면이 서버 `runs.live` 하나를 읽는다.
import * as React from 'react'
import type { LiveKind, LiveTask, ServerEvent } from '../api-types'
import { useLatest, useServerEvent } from '../shell/data'
import { type Waits, waitingTasks } from './shown-status'

const CHAT: ReadonlySet<string> = new Set(['turn', 'approval', 'approval_answered', 'done', 'error', 'closed'])

/** 표시가 바뀔 수 있는 Run · 대화 이벤트. 글이 흐르는 이벤트는 뺀다 */
export const changesLive = (e: ServerEvent): boolean => e.kind === 'run' || (e.kind === 'chat' && CHAT.has(e.data.type))

/** 할 일 번호(자유 대화는 세션 id) → 표시 */
export type LiveKinds = ReadonlyMap<string, LiveKind>

export const liveKinds = (items: LiveTask[] | undefined): LiveKinds =>
  new Map((items ?? []).flatMap((l) => (l.ref || l.session ? [[(l.ref ?? l.session)!, l.kind] as const] : [])))

/** 지금 열어 둔 방에는 「답 옴」을 달지 않는다: 보고 있는 답은 읽은 것이고, 읽음(`chat.seen`)이 서버에 닿기 전에 잠깐 뜨지 않게 한다 */
export function withoutOpen(live: LiveKinds, open: readonly (string | undefined)[]): LiveKinds {
  const seen = open.filter((o): o is string => !!o && live.get(o) === 'answered')
  if (!seen.length) return live
  const rest = new Map(live)
  for (const o of seen) rest.delete(o)
  return rest
}

export function useLive(active: boolean): { kinds: LiveKinds; waits: Waits } {
  const live = useLatest('runs.live', {}, { active, scopes: ['tasks', 'runs', 'chat'] })
  useServerEvent((e) => changesLive(e) && live.reload())
  return React.useMemo(() => ({ kinds: liveKinds(live.data?.items), waits: waitingTasks(live.data?.items) }), [live.data])
}

/** 표시만 쓰는 화면 (할 일을 칸으로 나누지 않는다) */
export const useLiveKinds = (active: boolean): LiveKinds => useLive(active).kinds
