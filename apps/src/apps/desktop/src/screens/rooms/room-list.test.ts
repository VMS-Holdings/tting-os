import { describe, expect, it } from 'vitest'
import { RUNS, SESSIONS } from '../../fixtures/data'
import { byDay, continueCommand, roomList } from './room-list'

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
  it('지운 할 일의 Run 은 넣지 않는다', () => {
    expect(roomList([], [{ ...run, task_title: null }], null)).toEqual([])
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
