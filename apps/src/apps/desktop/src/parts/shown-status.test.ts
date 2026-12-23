import { describe, expect, it } from 'vitest'
import { TASK_STATUSES, type LiveKind, type LiveTask, type TaskStatus } from '../api-types'
import { planMove, shownOf, shownStatus, waitingTasks } from './shown-status'

const row = (ref: string | null, review: boolean, kind: LiveKind = 'approval'): LiveTask => ({ ref, title: null, project: null, kind, review, working: false, at: '', since: null, model: null, run: null, session: 'S1', approval: null })

// role-developer/scripts/pairwise.mjs 의 조합: 저장된 상태 × 기다림 × 옮길 칸
const CASES: [TaskStatus, boolean, TaskStatus, shown: TaskStatus, plan: ReturnType<typeof planMove>][] = [
  ['todo', true, 'todo', 'in_review', { save: false, held: true }],
  ['todo', true, 'in_progress', 'in_review', { save: true, held: true }],
  ['todo', true, 'in_review', 'in_review', null],
  ['todo', true, 'done', 'in_review', { save: true, held: false }],
  ['todo', false, 'todo', 'todo', null],
  ['in_progress', false, 'in_review', 'in_progress', { save: true, held: false }],
  ['in_progress', true, 'in_progress', 'in_review', { save: false, held: true }],
  ['in_progress', true, 'done', 'in_review', { save: true, held: false }],
  ['in_progress', false, 'todo', 'in_progress', { save: true, held: false }],
  ['backlog', false, 'in_progress', 'backlog', { save: true, held: false }],
  ['backlog', true, 'in_review', 'in_review', null],
  ['backlog', true, 'canceled', 'in_review', { save: true, held: false }],
  ['in_review', true, 'todo', 'in_review', { save: true, held: true }],
  ['in_review', true, 'in_review', 'in_review', null],
  ['in_review', false, 'in_progress', 'in_review', { save: true, held: false }],
  ['done', true, 'done', 'done', null],
  ['done', true, 'in_review', 'done', { save: true, held: false }],
  ['done', true, 'todo', 'done', { save: true, held: true }],
  ['canceled', true, 'canceled', 'canceled', null],
  ['canceled', true, 'in_progress', 'canceled', { save: true, held: true }],
]

describe('할 일이 보이는 칸', () => {
  it.each(CASES)('%s · 기다림 %s → %s', (stored, waits, to, shown, plan) => {
    expect(shownStatus(stored, waits)).toBe(shown)
    expect(planMove(stored, waits, to)).toEqual(plan)
  })

  it('상태를 못 읽은 할 일도 기다리면 검토, 아니면 그대로 비어 있다', () => {
    expect(shownStatus(null, true)).toBe('in_review')
    expect(shownStatus(null, false)).toBeNull()
  })

  it('기다림은 서버의 `review` 로만 안다: 질문이 더 급해도 결과가 기다리면 검토다', () => {
    const waits = waitingTasks([row('#A', true), row('#B', false, 'question'), row('#C', true, 'question'), row(null, true)])
    expect([...waits]).toEqual(['#A', '#C'])
    expect(waitingTasks(undefined).size).toBe(0)
    expect(shownOf({ ref: '#B', status: 'todo' }, waits)).toBe('todo')
    expect(shownOf({ ref: '#C', status: 'todo' }, waits)).toBe('in_review')
  })
})

describe('성질', () => {
  const every = (check: (s: TaskStatus, waits: boolean, to: TaskStatus) => void) => {
    for (const s of TASK_STATUSES) for (const w of [true, false]) for (const to of TASK_STATUSES) check(s, w, to)
  }

  it('불변: 기다리지 않으면 저장된 상태 그대로, 끝난 할 일은 기다려도 그대로다', () =>
    every((s, w) => {
      if (!w || s === 'done' || s === 'canceled') expect(shownStatus(s, w)).toBe(s)
      else expect(shownStatus(s, w)).toBe('in_review')
    }))

  it('멱등: 보이는 칸을 다시 계산해도 같다', () => every((s, w) => expect(shownStatus(shownStatus(s, w), w)).toBe(shownStatus(s, w))))

  it('왕복: 기다림이 생겼다 사라지면 원래 자리다', () =>
    every((s) => {
      shownStatus(s, true)
      expect(shownStatus(s, false)).toBe(s)
    }))

  it('끌기는 말없이 무시되지 않는다: 다른 칸에 놓으면 저장하거나 까닭을 말하고, 기다림이 끝나면 놓은 칸에 있다', () =>
    every((s, w, to) => {
      const plan = planMove(s, w, to)
      if (to === shownStatus(s, w)) return expect(plan).toBeNull()
      expect(plan!.save || plan!.held).toBe(true)
      const after = plan!.save ? to : s
      expect(shownStatus(after, false)).toBe(to)
      expect(shownStatus(after, w) === to).toBe(!plan!.held)
    }))
})
