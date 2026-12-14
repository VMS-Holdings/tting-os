import { describe, expect, it } from 'vitest'
import { fromTarget, parseHash, toHash } from './nav'

describe('해시 라우팅', () => {
  it('해시 → Route', () => {
    expect(parseHash('#/today')).toEqual({ screen: 'today' })
    expect(parseHash('#/rooms?task=%23T1001&run=R4001')).toEqual({ screen: 'rooms', task: '#T1001', run: 'R4001' })
    expect(parseHash('#/rooms?session=S1&seq=12')).toEqual({ screen: 'rooms', session: 'S1', seq: 12 })
    expect(parseHash('#/settings?tab=tools')).toEqual({ screen: 'settings', tab: 'tools' })
    expect(parseHash('#/quick')).toBe('quick')
    expect(parseHash('#/nope')).toBeNull()
    expect(parseHash('')).toBeNull()
  })
  it('Route → 해시 → Route 가 같다', () => {
    for (const r of [
      { screen: 'today' as const },
      { screen: 'rooms' as const, task: '#T1001', run: 'R4001' },
      { screen: 'note' as const, key: '@inbox', ref: '#M2003' },
      { screen: 'note' as const, key: '회의-노트/12월' },
      { screen: 'graph' as const, key: 'urn:x/y z' },
      { screen: 'rooms' as const, session: 'S1', seq: 4 },
    ])
      expect(parseHash(toHash(r))).toEqual(r)
  })
  it('알림 route 문자열 · 객체', () => {
    expect(fromTarget('#/docs')).toEqual({ screen: 'docs' })
    expect(fromTarget({ screen: 'rooms', task: '#T1', extra: 1 })).toEqual({ screen: 'rooms', task: '#T1' })
    expect(fromTarget('#/members')).toEqual({ screen: 'people' })
    expect(parseHash('#/members')).toEqual({ screen: 'people' })
  })
})
