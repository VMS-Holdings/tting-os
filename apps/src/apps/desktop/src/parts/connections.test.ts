import { describe, expect, it } from 'vitest'
import type { Connection } from '../api-types'
import { connectionMarks, dayDiff, lastContacts } from './connections-data'

const c = (date: string, handles: string[], kind: Connection['kind'] = 'contact'): Connection => ({
  date,
  kind,
  item_kind: 'message',
  title: `${date} ${handles.join(',')}`,
  url: null,
  handles,
})

describe('연결 날짜 축', () => {
  const items = [c('2026-12-10', ['jin', 'kim']), c('2026-12-16', ['kim'], 'due'), c('2026-12-20', ['jin']), c('2026-12-20', ['lee', 'kim'])]

  it('나를 보면 나를 뺀 사람들, 나만 닿은 원문은 빠진다', () => {
    const m = connectionMarks(items, 'jin', true)
    expect([...m.keys()].sort()).toEqual(['2026-12-10', '2026-12-16', '2026-12-20'])
    expect([...m.get('2026-12-20')!.keys()].sort()).toEqual(['kim', 'lee'])
  })

  it('다른 사람을 보면 그 사람이 닿은 것만, 혼자면 그 사람', () => {
    const m = connectionMarks(items, 'kim', false)
    expect([...m.get('2026-12-10')!.keys()]).toEqual(['jin'])
    expect([...m.get('2026-12-16')!.keys()]).toEqual(['kim'])
    expect([...m.get('2026-12-20')!.keys()]).toEqual(['lee'])
  })

  it('최근 연결은 오늘까지만', () => {
    const last = lastContacts(items, '2026-12-14')
    expect(last.get('kim')).toBe('2026-12-10')
    expect(last.has('lee')).toBe(false)
  })

  it('날짜 차이', () => {
    expect(dayDiff('2026-12-14', '2026-12-28')).toBe(14)
    expect(dayDiff('2026-12-14', '2026-12-13')).toBe(-1)
  })
})
