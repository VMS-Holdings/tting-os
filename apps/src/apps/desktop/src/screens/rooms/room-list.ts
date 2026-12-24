// 왼쪽 대화 목록의 줄: 대화 세션 + 아직 대화는 없지만 Run 이 있거나 지금 열어 둔 할 일 방
import type { LiveKind, Run, Session, TaskStatus, Topic } from '../../api-types'
import type { LiveKinds } from '../../parts/live'
import { urgent } from '../../parts/live-order'
import { NO_WAITS, shownStatus, type Waits } from '../../parts/shown-status'

/** `title`: 할 일 방이면 그 할 일의 제목, 자유 대화면 처음 보낸 글 */
export type Room = Pick<Session, 'id' | 'kind' | 'task_ref' | 'task_title' | 'task_status' | 'date' | 'title' | 'model' | 'last_at' | 'from_free' | 'project' | 'topic_id' | 'parent_session_id' | 'role'>

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const day = (iso: string) => ymd(new Date(iso))
const shift = (d: Date, days: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + days)

const taskRoom = (ref: string, title: string | null, status: TaskStatus | null, at: string, model: string | null): Room => ({
  id: `task:${ref}`,
  kind: 'app',
  task_ref: ref,
  task_title: title,
  task_status: status,
  date: day(at),
  title,
  model,
  last_at: at,
})

/** `free`: 일반 대화 목록이면 할 일에 붙은 대화도 처음 보낸 글을 이름으로 쓴다 */
export function roomList(sessions: Session[], runs: Run[], open: { ref: string; title: string | null; status: TaskStatus | null; at: string } | null, free = false): Room[] {
  const out: Room[] = sessions.map((s) => ({ ...s, title: free ? s.title || s.task_title : s.task_title || s.title }))
  const has = new Set(sessions.map((s) => s.task_ref))
  for (const r of [...runs].sort((a, b) => b.updated_at.localeCompare(a.updated_at))) {
    if (!r.task_ref || !r.task_title || has.has(r.task_ref)) continue
    has.add(r.task_ref)
    out.push(taskRoom(r.task_ref, r.task_title, r.task_status ?? null, r.updated_at, r.model))
  }
  if (open && !has.has(open.ref)) out.push(taskRoom(open.ref, open.title, open.status, open.at, null))
  return out
}

export interface ChatNode {
  room: Room
  children: ChatNode[]
}
export const below = (n: ChatNode): Room[] => n.children.flatMap((c) => [c.room, ...below(c)])
export type ChatGroupBy = 'topic' | 'day'
export type ChatGroup = { key: string; rows: ChatNode[] } & ({ kind: 'day'; day: string } | { kind: 'topic'; topic: Topic | null })

const newest = (a: Room, b: Room) => b.last_at.localeCompare(a.last_at)

/** 맡긴 일은 맡긴 대화 아래에 둔다 (맡긴 순). 맡긴 대화가 목록에 없으면 보통 대화다 */
export function chatNodes(rooms: Room[]): ChatNode[] {
  const ids = new Set(rooms.map((r) => r.id))
  const under = (r: Room) => !!r.parent_session_id && ids.has(r.parent_session_id)
  const node = (room: Room): ChatNode => ({
    room,
    children: rooms
      .filter((r) => r.parent_session_id === room.id)
      .sort((a, b) => a.id.localeCompare(b.id))
      .map(node),
  })
  return rooms
    .filter((r) => !under(r))
    .sort(newest)
    .map(node)
}

/** 그 대화와 그 아래 맡긴 일 전부. 옮기거나 지울 때 함께 간다 */
export const withDelegated = <T extends Pick<Session, 'id' | 'parent_session_id'>>(rooms: T[], id: string): string[] => [id, ...rooms.filter((r) => r.parent_session_id === id).flatMap((r) => withDelegated(rooms, r.id))]

/** 맡긴 일의 표시: 그 대화와 다시 맡긴 일 가운데 가장 급한 것 */
export function liveUnder(rooms: Room[], live: LiveKinds, id: string): LiveKind | undefined {
  const at = (nodes: ChatNode[]): ChatNode | undefined => {
    for (const n of nodes) {
      const found = n.room.id === id ? n : at(n.children)
      if (found) return found
    }
  }
  const n = at(chatNodes(rooms))
  return n && urgent([n.room, ...below(n)].map((r) => live.get(r.id)))?.kind
}

/** 일반 대화 묶음: 주제별(만든 순, 주제 없는 것은 맨 끝) 또는 날짜별(새것부터). 주제가 하나도 없으면 날짜별이다 */
export function chatGroups(rooms: Room[], topics: Topic[], by: ChatGroupBy): ChatGroup[] {
  const nodes = chatNodes(rooms)
  if (by === 'topic' && topics.length) {
    const of = (id: string | null) => nodes.filter((n) => (topics.some((t) => t.id === n.room.topic_id) ? n.room.topic_id : null) === id)
    const rest = of(null)
    return [
      ...topics.map((topic): ChatGroup => ({ kind: 'topic', key: `topic:${topic.id}`, topic, rows: of(topic.id) })),
      ...(rest.length ? [{ kind: 'topic' as const, key: 'topic:', topic: null, rows: rest }] : []),
    ]
  }
  const m = new Map<string, ChatNode[]>()
  for (const n of nodes) m.set(n.room.date, [...(m.get(n.room.date) ?? []), n])
  return [...m.entries()].sort((a, b) => b[0].localeCompare(a[0])).map(([d, rows]) => ({ kind: 'day', key: `day:${d}`, day: d, rows }))
}

/** 주제가 없는 대화에 권할 주제: 같은 project 폴더의 대화가 든 주제 */
export function topicFor(room: Room, rooms: Room[], topics: Topic[]): Topic | null {
  if (!room.project || room.topic_id) return null
  const same = rooms.find((r) => r.topic_id && r.project === room.project)
  return topics.find((t) => t.id === same?.topic_id) ?? null
}

export type GroupStatus = 'in_review' | 'in_progress' | 'todo' | 'done'
export type RoomGroup = { key: string; rooms: Room[] } & (
  | { kind: 'status'; status: GroupStatus }
  | { kind: 'day'; day: string }
  /** `to` 는 그 주 일요일이거나, 최근 7일에 걸치면 그 전날 */
  | { kind: 'week'; from: string; to: string }
)

/** 상태를 아직 못 읽은 방(막 연 방)은 Todo 에 둔다 */
const STATUS_GROUPS: [GroupStatus, (TaskStatus | null)[]][] = [
  ['in_review', ['in_review']],
  ['in_progress', ['in_progress']],
  ['todo', ['todo', 'backlog', null]],
  ['done', ['done']],
]
export const RECENT_DAYS = 7

/**
 * 할 일 방 묶음: 안 끝난 방은 언제 것이든 상태별로 맨 위에 둔다. 최근 7일(오늘 포함)에 끝난 방은 Done,
 * 취소된 최근 방은 날짜별, 그보다 오래된 끝난 방은 주(월~일)별. 모두 새것부터.
 * 상태를 아직 못 읽은 오래된 방은 끝났는지 알 수 없어 주별에 둔다.
 */
export function roomGroups(rooms: Room[], now = new Date(), waits: Waits = NO_WAITS): RoomGroup[] {
  const since = ymd(shift(now, 1 - RECENT_DAYS))
  const sorted = [...rooms].sort((a, b) => b.last_at.localeCompare(a.last_at))
  const waiting = (r: Room) => !!r.task_ref && waits.has(r.task_ref)
  const shown = (r: Room) => shownStatus(r.task_status ?? null, waiting(r))
  const isOpen = (r: Room) => !['done', 'canceled', null].includes(shown(r))
  const isRecent = (r: Room) => day(r.last_at) >= since || isOpen(r)
  const recent = sorted.filter(isRecent)
  const out: RoomGroup[] = []
  for (const [status, has] of STATUS_GROUPS) {
    const list = recent.filter((r) => has.includes(shown(r)))
    if (list.length) out.push({ kind: 'status', key: `status:${status}`, status, rooms: list })
  }
  const grouped = new Set(out.flatMap((g) => g.rooms))
  const push = (g: RoomGroup, r: Room) => {
    const at = out.find((o) => o.key === g.key)
    if (at) at.rooms.push(r)
    else out.push(g)
  }
  for (const r of recent) if (!grouped.has(r)) push({ kind: 'day', key: `day:${day(r.last_at)}`, day: day(r.last_at), rooms: [r] }, r)
  const until = ymd(shift(now, -RECENT_DAYS))
  for (const r of sorted.filter((x) => !isRecent(x))) {
    const d = new Date(r.last_at)
    const monday = shift(d, -((d.getDay() + 6) % 7))
    const sunday = ymd(shift(monday, 6))
    push({ kind: 'week', key: `week:${ymd(monday)}`, from: ymd(monday), to: sunday < until ? sunday : until, rooms: [r] }, r)
  }
  return out
}

/** 같은 엔진 세션을 터미널에서 이어 가는 명령. 엔진은 세션을 시작한 폴더에서만 이어 준다 */
export function continueCommand(s: Pick<Session, 'claude_session_id' | 'cwd' | 'engine'>): string | null {
  if (!s.claude_session_id) return null
  const cd = s.cwd ? `cd '${s.cwd.replace(/'/g, `'\\''`)}' && ` : ''
  return `${cd}${s.engine === 'agy' ? 'agy' : 'claude'} --resume ${s.claude_session_id}`
}
