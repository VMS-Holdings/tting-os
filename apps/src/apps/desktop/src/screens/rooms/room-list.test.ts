import { describe, expect, it } from 'vitest'
import { RUNS, SESSIONS } from '../../fixtures/data'
import { byDay, continueCommand, type Room, roomGroups, roomList } from './room-list'

const sessions = SESSIONS.filter((s) => s.kind !== 'run')
const run = { ...RUNS[0]!, task_id: 'T9', task_ref: '#T9', task_title: 'New task', task_status: 'in_review' as const, state: 'done' as const }

describe('대화 목록', () => {
  it('할 일 방은 할 일의 제목, 자유 대화는 처음 보낸 글이 이름이다', () => {
    const titles = new Map(roomList(sessions, [], null).map((r) => [r.id, r.title]))
    const task = sessions.find((s) => s.id === 'S3001')!
    expect(task.title).toBe('Where are we on the billing report automation?')
    expect(titles.get('S3001')).toBe(task.task_title)
    expect(titles.get('S3003')).toBe('Billing SQL question')
    expect(roomList([{ ...task, task_title: null }], [], null)[0]!.title).toBe(task.title)
  })
  it('대화 없이 Run 만 있는 할 일 방을 한 줄로 보인다', () => {
    const rows = roomList(sessions, [run, { ...run, id: 'R2', updated_at: '2020-01-01T00:00:00Z' }, ...RUNS], null)
    expect(rows.filter((r) => r.task_ref === '#T9')).toMatchObject([{ title: 'New task', last_at: run.updated_at, task_status: 'in_review' }])
    expect(rows).toHaveLength(sessions.length + 1)
  })
  it('지금 연 할 일 방은 대화도 Run 도 없어도 있다', () => {
    const open = { ref: '#T9', title: 'New task', status: 'todo' as const, at: new Date().toISOString() }
    expect(roomList([], [], open)).toMatchObject([{ task_ref: '#T9', title: 'New task', task_status: 'todo' }])
    expect(roomList(sessions, [], { ...open, ref: '#T1001' })).toHaveLength(sessions.length)
    expect(byDay(roomList(sessions, [], open))[0]![1][0]!.task_ref).toBe('#T9')
  })
  it('일반 대화 목록에서는 할 일에 붙은 대화도 처음 보낸 글이 이름이고, 대화 탭에서는 할 일 제목이다', () => {
    const linked = { ...sessions.find((s) => s.id === 'S3001')!, id: 'S9', title: 'Fill in the loan plan PDF', from_free: true }
    expect(roomList([linked], [], null, true)[0]!.title).toBe('Fill in the loan plan PDF')
    expect(roomList([linked], [], null)[0]!.title).toBe(linked.task_title)
    expect(roomList([{ ...linked, title: null }], [], null, true)[0]!.title).toBe(linked.task_title)
    // 왕복: 이름 말고는 그대로다
    const { title: _a, ...rest } = roomList([linked], [], null, true)[0]!
    const { title: _b, ...orig } = linked
    expect(rest).toEqual(orig)
  })
  it('지운 할 일의 Run 은 넣지 않는다', () => {
    expect(roomList([], [{ ...run, task_title: null }], null)).toEqual([])
  })
})

describe('할 일 방 묶음', () => {
  // 2026-12-18 금요일 15:00 (지역 시각)
  const now = new Date(2026, 11, 18, 15, 0)
  const at = (days: number, hour = 10) => new Date(2026, 11, 18 + days, hour).toISOString()
  const room = (id: string, status: Room['task_status'], days: number, hour = 10): Room => ({ id, kind: 'app', task_ref: `#${id}`, task_title: id, task_status: status, date: '', title: id, model: null, last_at: at(days, hour) })
  const shape = (rooms: Room[]) => roomGroups(rooms, now).map((g) => [g.key, g.rooms.map((r) => r.id)])

  it('최근 7일은 In Review · In Progress · Todo · Done 순서이고 Todo 에 Backlog 와 상태 모르는 방이 든다', () => {
    const rooms = [room('done', 'done', 0, 14), room('todo', 'todo', -1), room('back', 'backlog', -6), room('wip', 'in_progress', -2), room('rev', 'in_review', -3), room('new', null, 0, 9)]
    expect(shape(rooms)).toEqual([
      ['status:in_review', ['rev']],
      ['status:in_progress', ['wip']],
      ['status:todo', ['new', 'todo', 'back']],
      ['status:done', ['done']],
    ])
  })
  it('최근 7일의 취소된 방은 상태 묶음 아래 날짜별로 간다', () => {
    expect(shape([room('a', 'canceled', 0), room('b', 'canceled', -1), room('c', 'done', -1), room('d', 'canceled', 0, 12)])).toEqual([
      ['status:done', ['c']],
      ['day:2026-12-18', ['d', 'a']],
      ['day:2026-12-17', ['b']],
    ])
  })
  it('7일보다 오래된 방은 상태와 상관없이 월~일 주로 묶고, 최근 7일에 걸친 주는 그 전날까지로 적는다', () => {
    const groups = roomGroups([room('w1', 'in_review', -7), room('w2', 'done', -11), room('w3', 'in_progress', -12), room('w4', 'todo', -40)], now)
    expect(groups.map((g) => [g.key, g.rooms.map((r) => r.id)])).toEqual([
      ['week:2026-12-07', ['w1', 'w2']],
      ['week:2026-11-30', ['w3']],
      ['week:2026-11-02', ['w4']],
    ])
    expect(groups[0]).toMatchObject({ kind: 'week', from: '2026-12-07', to: '2026-12-11' })
    expect(groups[1]).toMatchObject({ from: '2026-11-30', to: '2026-12-06' })
  })
})

describe('터미널에서 이어 가기', () => {
  it('그 세션의 폴더로 간다', () => {
    const term = SESSIONS.find((s) => s.kind === 'terminal')!
    expect(continueCommand(term)).toBe(`cd '${term.cwd}' && claude --resume ${term.claude_session_id}`)
    expect(term.cwd).not.toMatch(/\.tting$/)
    expect(continueCommand({ claude_session_id: 'a', cwd: "/Users/a/it's", engine: 'agy' })).toBe(`cd '/Users/a/it'\\''s' && agy --resume a`)
    expect(continueCommand({ claude_session_id: null, cwd: '/a', engine: 'claude' })).toBeNull()
  })
})
