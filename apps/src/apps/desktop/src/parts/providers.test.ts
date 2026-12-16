import { describe, expect, it } from 'vitest'
import type { Provider } from '../api-types'
import { providerName, usageStale, withUsage } from './providers'

const p = (id: string, over: Partial<Provider>): Provider => ({ id, accounts: [], primary: null, usage: null, installed: true, switchable: true, ...over })
const limit = [{ label: '5-hour window', percent: 42 }]

describe('AI 사용량 고리에 보일 제공자', () => {
  it('사용량 자료가 있는 제공자만 남긴다', () => {
    const list = [p('claude', { usage: limit }), p('agy', { usage: null }), p('codex', { usage: [] }), p('grok', { usage: limit, installed: false })]
    expect(withUsage(list).map((x) => x.id)).toEqual(['claude'])
  })
  it('하나도 없으면 빈 목록이다 (구간 전체를 숨긴다)', () => {
    expect(withUsage(undefined)).toEqual([])
    expect(withUsage([p('claude', {}), p('agy', { usage: [] })])).toEqual([])
  })
  it('모르는 제공자는 id 를 이름으로 쓴다', () => {
    expect(providerName('claude')).toBe('Claude Code')
    expect(providerName('agy')).toBe('Antigravity')
    expect(providerName('newone')).toBe('newone')
  })
})

describe('사용량을 새로 읽을 때', () => {
  const now = Date.parse('2026-03-07T02:00:00Z')
  it('읽은 지 2분이 넘으면 오래된 것이다', () => {
    expect(usageStale('2026-03-07T01:58:30Z', now)).toBe(false)
    expect(usageStale('2026-03-07T01:58:00Z', now)).toBe(false)
    expect(usageStale('2026-03-07T01:57:59Z', now)).toBe(true)
  })
  it('읽은 시각을 모르면 오래된 것으로 본다', () => {
    expect(usageStale(null, now)).toBe(true)
    expect(usageStale(undefined, now)).toBe(true)
  })
})
