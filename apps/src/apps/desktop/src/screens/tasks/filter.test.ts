import { describe, expect, it } from 'vitest'
import type { Item } from '../../api-types'
import { belongsIn } from '../../parts/task-source'
import { dueFilterOf, dueMatches, inTab, matchTasks, tabOf, visibleTasks, weekEnd } from './filter'

const item = (ref: string, status: Item['status'], title: string, topic?: string): Item => ({
  id: ref,
  ref,
  kind: 'task',
  title,
  body: null,
  status,
  priority: null,
  priority_level: null,
  workspace: 'main',
  project: null,
  due: null,
  tags: [],
  source: 'app',
  url: null,
  meta: topic ? { topic } : {},
  created_at: null,
  updated_at: null,
  done_at: null,
})

describe('task filter shared by the shell and the window views', () => {
  const all = [item('#1', 'todo', 'Ship login', 'auth'), item('#2', 'done', 'Write docs'), item('#3', 'canceled', 'Old'), item('#4', 'todo', 'Fix LOGIN bug', 'auth')]

  it('drops canceled, matches topic and text, then the tab', () => {
    const v = visibleTasks(all)
    expect(v.map((i) => i.ref)).toEqual(['#1', '#2', '#4'])
    expect(matchTasks(v, { q: '  login ' }).map((i) => i.ref)).toEqual(['#1', '#4'])
    expect(matchTasks(v, { topic: 'auth' }).map((i) => i.ref)).toEqual(['#1', '#4'])
    expect(inTab(v, 'done').map((i) => i.ref)).toEqual(['#2'])
  })

  it('승인 · 결과 확인을 기다리는 할 일은 검토 탭에 들고, 끝난 할 일은 그대로다', () => {
    const waits = new Set(['#1', '#2'])
    const refs = (tab: Parameters<typeof inTab>[1]) => inTab(all, tab, waits).map((i) => i.ref)
    expect(refs('in_review')).toEqual(['#1'])
    expect(refs('todo')).toEqual(['#4'])
    expect(refs('done')).toEqual(['#2'])
    expect(refs('all')).toHaveLength(all.length)
  })

  it('belongs in its project, or in its topic when it has none', () => {
    const t = item('#5', 'todo', 'x', 'auth')
    expect(belongsIn(t)).toBe('auth')
    expect(belongsIn({ ...t, project: 'main/web' })).toBe('web')
    expect(belongsIn(item('#6', 'todo', 'x'))).toBeNull()
  })

  it('reads an unknown tab as all', () => {
    expect(tabOf('in_review')).toBe('in_review')
    expect(tabOf('nope')).toBe('all')
    expect(tabOf(undefined)).toBe('all')
  })

  it('filters by assignee: an empty assignee is mine, a tag also names the person', () => {
    const mine = item('#1', 'todo', 'mine')
    const sarahs = { ...item('#2', 'todo', 'hers'), meta: { assignee: 'sarah' } }
    const tagged = { ...item('#3', 'todo', 'tagged'), tags: ['@sarah'] }
    const list = [mine, sarahs, tagged]
    expect(matchTasks(list, { assignee: 'alex', me: 'alex' }).map((i) => i.ref)).toEqual(['#1', '#3'])
    expect(matchTasks(list, { assignee: 'sarah', me: 'alex' }).map((i) => i.ref)).toEqual(['#2', '#3'])
    expect(matchTasks(list, { assignee: 'sarah', me: null }).map((i) => i.ref)).toEqual(['#2', '#3'])
  })

  it('filters by due: overdue leaves finished tasks out, this week runs from today to Sunday', () => {
    const today = '2026-12-15' // 화요일
    expect(weekEnd(today)).toBe('2026-12-20')
    expect(weekEnd('2026-12-20')).toBe('2026-12-20')
    const due = (ref: string, d: string | null, status: Item['status'] = 'todo') => ({ ...item(ref, status, ref), due: d })
    const list = [due('#late', '2026-12-14'), due('#late-done', '2026-12-10', 'done'), due('#today', today), due('#sun', '2026-12-20'), due('#next', '2026-12-21'), due('#none', null)]
    const refs = (f: Parameters<typeof matchTasks>[1]) => matchTasks(list, f, today).map((i) => i.ref)
    expect(refs({ due: 'overdue' })).toEqual(['#late'])
    expect(refs({ due: 'today' })).toEqual(['#today'])
    expect(refs({ due: 'week' })).toEqual(['#today', '#sun'])
    expect(refs({ due: 'none' })).toEqual(['#none'])
    expect(dueMatches(list[0]!, 'week', today)).toBe(false)
    expect(dueFilterOf('week')).toBe('week')
    expect(dueFilterOf('soon')).toBeNull()
  })

  it('filters by project name with or without the workspace in front', () => {
    const a = { ...item('#1', 'todo', 'a'), project: 'web' }
    const b = { ...item('#2', 'todo', 'b'), project: 'main/web' }
    const c = { ...item('#3', 'todo', 'c'), project: 'api' }
    expect(matchTasks([a, b, c], { project: 'web' }).map((i) => i.ref)).toEqual(['#1', '#2'])
  })
})
