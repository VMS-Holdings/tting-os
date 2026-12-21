import { describe, expect, it } from 'vitest'
import type { TaskMcp } from '../../api-types'
import { guideState } from './guide'

const row = (over: Partial<TaskMcp> = {}): TaskMcp => ({ account: 'a', enabled: true, needs_links: false, links: [], workspace: null, judges: true, criteria: null, open: 0, unsure: 0, last: { at: '2026-12-21T00:00:00Z', error: null }, ...over })

describe('할 일이 없을 때의 안내', () => {
  it('읽을 수 있는 계정이 없으면 연결을 권한다', () => {
    expect(guideState([])).toBe('connect')
    expect(guideState([row({ enabled: false })])).toBe('connect')
    expect(guideState([row({ needs_links: true, last: null })])).toBe('connect')
  })
  it('하나라도 처음 읽는 중이면 가져오는 중이다', () => {
    expect(guideState([row(), row({ last: null })])).toBe('reading')
  })
  it('다 읽었으면 배정된 일이 없는 것이고, 모두 실패했으면 읽지 못한 것이다', () => {
    const failed = row({ last: { at: '2026-12-21T00:00:00Z', error: 'timed out' } })
    expect(guideState([row(), failed])).toBe('none')
    expect(guideState([failed])).toBe('failed')
  })
  it('가져온 할 일이 있는데 이 화면에 없으면 다른 workspace 에 있다', () => {
    expect(guideState([row({ open: 3 })])).toBe('elsewhere')
  })
})
