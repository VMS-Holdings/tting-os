// 할 일(없으면 대화)에 지금 붙는 표시: 승인 대기 · 질문 대기 · 결과 확인 · 작업 중. 모든 화면이 서버 `runs.live` 하나를 읽는다.
import * as React from 'react'
import type { LiveKind, LiveTask, ServerEvent } from '../api-types'
import { useLatest, useServerEvent } from '../shell/data'

const CHAT: ReadonlySet<string> = new Set(['turn', 'approval', 'approval_answered', 'done', 'error', 'closed'])

/** 표시가 바뀔 수 있는 Run · 대화 이벤트. 글이 흐르는 이벤트는 뺀다 */
export const changesLive = (e: ServerEvent): boolean => e.kind === 'run' || (e.kind === 'chat' && CHAT.has(e.data.type))

/** 할 일 번호(자유 대화는 세션 id) → 표시 */
export type LiveKinds = ReadonlyMap<string, LiveKind>

export const liveKinds = (items: LiveTask[] | undefined): LiveKinds =>
  new Map((items ?? []).flatMap((l) => (l.ref || l.session ? [[(l.ref ?? l.session)!, l.kind] as const] : [])))

export function useLiveKinds(active: boolean): LiveKinds {
  const live = useLatest('runs.live', {}, { active, scopes: ['tasks', 'runs', 'chat'] })
  useServerEvent((e) => changesLive(e) && live.reload())
  return React.useMemo(() => liveKinds(live.data?.items), [live.data])
}
