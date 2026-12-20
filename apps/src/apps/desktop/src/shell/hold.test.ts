import { describe, expect, it } from 'vitest'
import { doubleTap, isHoldKey } from './hold'

const key = (key: string, more: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'repeat', boolean>> = {}) => ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...more })

describe('hold', () => {
  it('짧게 두 번 누르면 두 번째를 뗄 때 부른다', () => {
    const t = doubleTap()
    t.down(0)
    expect(t.up(90, 90)).toBe(false)
    t.down(300)
    expect(t.up(80, 380)).toBe(true)
    // 세 번째는 새 첫 번째다
    t.down(500)
    expect(t.up(80, 580)).toBe(false)
  })
  it('길게 눌렀거나, 사이가 멀거나, 끊기면 처음부터', () => {
    const t = doubleTap()
    t.down(0)
    expect(t.up(90, 90)).toBe(false)
    t.down(100)
    expect(t.up(400, 500)).toBe(false)
    t.down(550)
    expect(t.up(90, 640)).toBe(false)
    t.down(1100)
    expect(t.up(90, 1190)).toBe(false)
    t.down(1300)
    expect(t.up(90, 1390)).toBe(true)
    t.down(2000)
    t.up(90, 2090)
    t.cancel()
    t.down(2200)
    expect(t.up(90, 2290)).toBe(false)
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
