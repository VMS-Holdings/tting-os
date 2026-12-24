import { describe, expect, it } from 'vitest'
import { RUNS, SESSIONS } from '../../fixtures/data'
import { below, chatGroups, chatNodes, continueCommand, liveUnder, type Room, roomGroups, roomList, topicFor } from './room-list'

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
    expect(roomGroups(roomList(sessions, [], open)).flatMap((g) => g.rooms).some((r) => r.task_ref === '#T9')).toBe(true)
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
  it('승인 · 결과 확인을 기다리는 방은 상태 · 날짜와 상관없이 In Review 에 있고, 답하면 원래 묶음으로 돌아간다', () => {
    const rooms = [room('todo', 'todo', 0), room('wip', 'in_progress', -1), room('new', null, -2), room('done', 'done', -3), room('old', 'todo', -20), room('gone', 'done', -20)]
    const at = (waits: Set<string>) => roomGroups(rooms, now, waits).map((g) => [g.key, g.rooms.map((r) => r.id)])
    const before = at(new Set())
    expect(before.map(([k]) => k)).not.toContain('status:in_review')
    const all = at(new Set(rooms.map((r) => r.task_ref!)))
    expect(all.slice(0, 2)).toEqual([
      ['status:in_review', ['todo', 'wip', 'new', 'old']],
      ['status:done', ['done']],
    ])
    expect(all[2]![1]).toEqual(['gone'])
    expect(at(new Set())).toEqual(before)
  })

  it('안 끝난 방은 오래됐어도 상태 묶음에 있고, 끝난 방과 상태를 모르는 방만 주로 간다', () => {
    expect(shape([room('rev', 'in_review', -7), room('wip', 'in_progress', -12), room('todo', 'todo', -40), room('back', 'backlog', -41), room('done', 'done', -7), room('new', null, -8), room('now', 'todo', 0)])).toEqual([
      ['status:in_review', ['rev']],
      ['status:in_progress', ['wip']],
      ['status:todo', ['now', 'todo', 'back']],
      ['week:2026-12-07', ['done', 'new']],
    ])
  })
  it('7일보다 오래된 끝난 방은 월~일 주로 묶고, 최근 7일에 걸친 주는 그 전날까지로 적는다', () => {
    const groups = roomGroups([room('w1', 'canceled', -7), room('w2', 'done', -11), room('w3', 'done', -12), room('w4', 'canceled', -40)], now)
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

describe('일반 대화 묶음', () => {
  const room = (id: string, more: Partial<Room> = {}): Room => ({ id, kind: 'app', task_ref: null, task_title: null, task_status: null, date: '2026-12-21', title: id, model: null, last_at: `2026-12-21T0${id.length}:00:00Z`, ...more })
  const topics = [
    { id: 'a', workspace: null, title: 'A', layout: null },
    { id: 'b', workspace: null, title: 'B', layout: null },
  ]
  const rooms = [room('x', { topic_id: 'a' }), room('xx', { topic_id: 'a', parent_session_id: 'x' }), room('xxx', { project: 'acme/web' }), room('xxxx', { topic_id: 'gone', date: '2026-12-20' })]
  it('맡긴 일은 맡긴 대화 아래에 있고, 그 대화가 없으면 보통 대화다', () => {
    expect(chatNodes(rooms).map((n) => [n.room.id, n.children.map((c) => c.room.id)])).toEqual([
      ['xxxx', []],
      ['xxx', []],
      ['x', ['xx']],
    ])
    expect(chatNodes([rooms[1]!])[0]!.room.id).toBe('xx')
  })
  it('다시 맡긴 일은 맡은 대화 아래에 들어가고, 접힌 줄에는 그 아래까지 급한 것이 뜬다', () => {
    const deep = [...rooms, room('xxxxx', { parent_session_id: 'xx' })]
    const top = chatNodes(deep).find((n) => n.room.id === 'x')!
    expect(top.children[0]!.children.map((c) => c.room.id)).toEqual(['xxxxx'])
    expect(below(top).map((r) => r.id)).toEqual(['xx', 'xxxxx'])
    const live = new Map([['xx', 'answered' as const], ['xxxxx', 'question' as const]])
    expect(liveUnder(deep, live, 'xx')).toBe('question')
    expect(liveUnder(deep, live, 'xxx')).toBeUndefined()
  })
  it('주제는 만든 순서대로, 주제가 없거나 지운 주제의 대화는 맨 끝에 모인다', () => {
    expect(chatGroups(rooms, topics, 'topic').map((g) => [g.key, g.rows.length])).toEqual([
      ['topic:a', 1],
      ['topic:b', 0],
      ['topic:', 2],
    ])
  })
  it('주제가 하나도 없거나 날짜로 묶으면 날짜별이다', () => {
    const days = ['day:2026-12-21', 'day:2026-12-20']
    expect(chatGroups(rooms, [], 'topic').map((g) => g.key)).toEqual(days)
    expect(chatGroups(rooms, topics, 'day').map((g) => g.key)).toEqual(days)
  })
  it('같은 project 폴더의 대화가 든 주제를 권한다', () => {
    const all = [...rooms, room('xxxxx', { topic_id: 'b', project: 'acme/web' })]
    expect(topicFor(rooms[2]!, all, topics)?.id).toBe('b')
    expect(topicFor(rooms[0]!, all, topics)).toBeNull()
    expect(topicFor(rooms[2]!, rooms, topics)).toBeNull()
  })
})
