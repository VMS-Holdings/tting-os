import { describe, expect, it } from 'vitest'
import { isHoldKey, phaseAt, ringAt, voiceRingAt } from './hold'

const key = (key: string, more: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'repeat', boolean>> = {}) => ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...more })

describe('hold', () => {
  it('떨림은 1초에, 비서는 설정한 시간에', () => {
    expect([0, 999, 1000, 2999, 3000, 9000].map((ms) => phaseAt(ms, { showMs: 3000, voiceMs: null }))).toEqual(['none', 'none', 'warm', 'warm', 'called', 'called'])
  })
  it('1초보다 짧게 정하면 떨림 없이 나온다', () => {
    expect([0, 999, 1000].map((ms) => phaseAt(ms, { showMs: 1000, voiceMs: null }))).toEqual(['none', 'none', 'called'])
  })
  it('비서가 나온 뒤 정한 시간만큼 더 누르면 보이스 모드다', () => {
    const t = { showMs: 3000, voiceMs: 3000 }
    expect([2999, 3000, 5999, 6000].map((ms) => phaseAt(ms, t))).toEqual(['warm', 'called', 'called', 'voice'])
    expect([3000, 4500, 6000, 7000].map((ms) => voiceRingAt(ms, t))).toEqual([0, 0.5, 1, 1])
    expect(voiceRingAt(5000, { showMs: 3000, voiceMs: null })).toBe(0)
  })
  it('고리는 떨리기 시작할 때 비어 있고 비서가 나올 때 다 찬다', () => {
    expect([500, 1000, 2000, 3000, 4000].map((ms) => ringAt(ms, 3000))).toEqual([0, 0, 0.5, 1, 1])
    expect([500, 1000].map((ms) => ringAt(ms, 1000))).toEqual([0, 1])
  })
  it('macOS 는 ⌘, 그 밖은 Ctrl 을 혼자 눌렀을 때만', () => {
    expect(isHoldKey(key('Meta', { metaKey: true }), true)).toBe(true)
    expect(isHoldKey(key('Control', { ctrlKey: true }), false)).toBe(true)
    expect(isHoldKey(key('Control', { ctrlKey: true }), true)).toBe(false)
    expect(isHoldKey(key('Meta', { metaKey: true }), false)).toBe(false)
    expect(isHoldKey(key('Meta', { metaKey: true, shiftKey: true }), true)).toBe(false)
    expect(isHoldKey(key('Meta', { metaKey: true, repeat: true }), true)).toBe(false)
    expect(isHoldKey(key('k', { metaKey: true }), true)).toBe(false)
  })
})
