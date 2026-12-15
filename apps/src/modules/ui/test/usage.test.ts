import { describe, expect, it } from 'vitest'
import { USAGE_DANGER, USAGE_WARN, usageLevel } from '../src/components/usage'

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
