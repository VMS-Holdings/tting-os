import { describe, expect, it } from 'vitest'
import type { Item } from '../../api-types'
import { inTab, matchTasks, tabOf, visibleTasks } from './filter'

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
    expect(matchTasks(v, '  login ', null).map((i) => i.ref)).toEqual(['#1', '#4'])
    expect(matchTasks(v, '', 'auth').map((i) => i.ref)).toEqual(['#1', '#4'])
    expect(inTab(v, 'done').map((i) => i.ref)).toEqual(['#2'])
  })

  it('reads an unknown tab as all', () => {
    expect(tabOf('in_review')).toBe('in_review')
    expect(tabOf('nope')).toBe('all')
    expect(tabOf(undefined)).toBe('all')
  })
})
