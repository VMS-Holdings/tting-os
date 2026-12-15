import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { USAGE_DANGER, USAGE_WARN, UsageRing, ringLimits, usageLevel } from '../src/components/usage'

describe('사용량 단계', () => {
  it('80% 부터 warn, 95% 부터 danger', () => {
    expect([USAGE_WARN, USAGE_DANGER]).toEqual([80, 95])
    expect(usageLevel(0)).toBe('normal')
    expect(usageLevel(79.9)).toBe('normal')
    expect(usageLevel(80)).toBe('warn')
    expect(usageLevel(94.9)).toBe('warn')
    expect(usageLevel(95)).toBe('danger')
    expect(usageLevel(140)).toBe('danger')
  })
})

describe('사용량 고리', () => {
  const levels = (limits: number[]) => {
    const svg = renderToStaticMarkup(createElement(UsageRing, { provider: 'claude', name: 'Claude Code', limits }))
    return [...svg.matchAll(/data-level="(\w+)"/g)].map((m) => m[1])
  }

  it('한도가 셋 이상이면 가장 많이 쓴 둘만, 바깥이 가장 많이 쓴 것', () => {
    expect(ringLimits([42, 71, 93])).toEqual([93, 71])
    expect(ringLimits([85, 0, 0, 96])).toEqual([96, 85])
    expect(levels([42, 71, 93])).toEqual(['warn', 'normal'])
    expect(levels([85, 0, 0, 96])).toEqual(['danger', 'warn'])
  })
  it('둘이면 많이 쓴 쪽이 바깥, 하나면 고리 하나', () => {
    expect(ringLimits([23, 54])).toEqual([54, 23])
    expect(levels([10, 82])).toEqual(['warn', 'normal'])
    expect(levels([12])).toEqual(['normal'])
    expect(levels([])).toEqual([])
  })
  it('받은 목록의 순서는 바꾸지 않는다', () => {
    const limits = [42, 71, 93]
    ringLimits(limits)
    expect(limits).toEqual([42, 71, 93])
  })
})
