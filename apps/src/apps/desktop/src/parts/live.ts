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

/** 지금 화면에 보이는 대화 (세션 id → 보고 있는 칸 수). 대화가 보이는 동안 `useSeen` 이 올린다 */
const seeing = new Map<string, number>()
const watchers = new Set<() => void>()
let seeingNow: ReadonlySet<string> = new Set()

function publishSeeing() {
  seeingNow = new Set(seeing.keys())
  for (const w of watchers) w()
}

/** 이 대화를 보고 있다. 돌려준 함수를 부르면 내린다 */
export function markSeeing(session: string): () => void {
  seeing.set(session, (seeing.get(session) ?? 0) + 1)
  publishSeeing()
  return () => {
    const left = (seeing.get(session) ?? 1) - 1
    if (left > 0) seeing.set(session, left)
    else seeing.delete(session)
    publishSeeing()
  }
}

const watchSeeing = (w: () => void) => (watchers.add(w), () => void watchers.delete(w))
export const seeingSessions = (): ReadonlySet<string> => seeingNow
const useSeeing = (): ReadonlySet<string> => React.useSyncExternalStore(watchSeeing, seeingSessions)

/** side navigation 한 줄에 붙는 것: 표시가 붙은 줄 수, 내 차례가 있는지, 도는 Run · 답하는 대화가 있는지 */
export interface SideLive {
  n: number
  mine: boolean
  working: boolean
}

const NONE: SideLive = { n: 0, mine: false, working: false }

/**
 * side navigation 의 「할 일」 · 「일반 대화」에 붙는 수. 목록에서 표시가 붙은 줄을 그대로 센다: 할 일에 이어진 줄은 「할 일」, 나머지는 「일반 대화」.
 * 지금 보고 있는 대화의 「답 옴」은 목록처럼 세지 않는다.
 */
export function sideLive(items: LiveTask[] | undefined, seen: ReadonlySet<string> = new Set()): { tasks: SideLive; chats: SideLive } {
  const out = { tasks: { ...NONE }, chats: { ...NONE } }
  for (const l of items ?? []) {
    if (!l.ref && !l.session) continue
    // 보고 있는 답은 읽은 것이다. 그 밑에서 도는 것이 있으면 그것만 남는다
    const read = l.kind === 'answered' && !!l.session && seen.has(l.session)
    if (read && !l.working) continue
    const row = l.ref ? out.tasks : out.chats
    row.n += 1
    if (l.working) row.working = true
    if (l.kind !== 'working' && !read) row.mine = true
  }
  return out
}

export function useSideLive(): { tasks: SideLive; chats: SideLive } {
  const live = useLatest('runs.live', {}, { scopes: ['tasks', 'runs', 'chat'] })
  useServerEvent((e) => changesLive(e) && live.reload())
  const seen = useSeeing()
  return React.useMemo(() => sideLive(live.data?.items, seen), [live.data, seen])
}

/** 표시만 쓰는 화면 (할 일을 칸으로 나누지 않는다) */
export const useLiveKinds = (active: boolean): LiveKinds => useLive(active).kinds
