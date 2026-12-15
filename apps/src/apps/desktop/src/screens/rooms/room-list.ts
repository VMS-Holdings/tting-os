// 왼쪽 대화 목록의 줄: 대화 세션 + 아직 대화는 없지만 Run 이 있거나 지금 열어 둔 할 일 방
import type { Run, Session, TaskStatus } from '../../api-types'
import { runLive } from './run-state'

/** `title`: 할 일 방이면 그 할 일의 제목, 자유 대화면 처음 보낸 글 */
export type Room = Pick<Session, 'id' | 'kind' | 'task_ref' | 'task_title' | 'task_status' | 'date' | 'title' | 'model' | 'last_at' | 'busy'>

const day = (iso: string) => {
  const d = new Date(iso)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

const taskRoom = (ref: string, title: string | null, status: TaskStatus | null, at: string, model: string | null, busy: boolean): Room => ({
  id: `task:${ref}`,
  kind: 'app',
  task_ref: ref,
  task_title: title,
  task_status: status,
  date: day(at),
  title,
  model,
  last_at: at,
  busy,
})

export function roomList(sessions: Session[], runs: Run[], open: { ref: string; title: string | null; status: TaskStatus | null; at: string } | null): Room[] {
  const out: Room[] = sessions.map((s) => ({ ...s, title: s.task_title || s.title }))
  const has = new Set(sessions.map((s) => s.task_ref))
  for (const r of [...runs].sort((a, b) => b.updated_at.localeCompare(a.updated_at))) {
    if (!r.task_ref || !r.task_title || has.has(r.task_ref)) continue
    has.add(r.task_ref)
    out.push(taskRoom(r.task_ref, r.task_title, null, r.updated_at, r.model, runLive(r.state)))
  }
  if (open && !has.has(open.ref)) out.push(taskRoom(open.ref, open.title, open.status, open.at, null, false))
  return out
}

/** 날짜별 묶음 (새것부터) */
export function byDay(rooms: Room[]): [string, Room[]][] {
  const m = new Map<string, Room[]>()
  for (const r of [...rooms].sort((a, b) => b.last_at.localeCompare(a.last_at))) m.set(r.date, [...(m.get(r.date) ?? []), r])
  return [...m.entries()].sort((a, b) => b[0].localeCompare(a[0]))
}

/** 같은 엔진 세션을 터미널에서 이어 가는 명령. 엔진은 세션을 시작한 폴더에서만 이어 준다 */
export function continueCommand(s: Pick<Session, 'claude_session_id' | 'cwd' | 'engine'>): string | null {
  if (!s.claude_session_id) return null
  const cd = s.cwd ? `cd '${s.cwd.replace(/'/g, `'\\''`)}' && ` : ''
  return `${cd}${s.engine === 'agy' ? 'agy' : 'claude'} --resume ${s.claude_session_id}`
}
