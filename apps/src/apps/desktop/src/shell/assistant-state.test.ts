import { afterEach, describe, expect, it } from 'vitest'
import { dismiss, held, interrupted, peekMode, released, setHoldTimes, setMode } from './assistant-state'

describe('assistant-state', () => {
  afterEach(() => {
    dismiss()
    setHoldTimes({ showMs: 3000, voiceMs: 3000 })
  })
  it('3초에 나오고, 손을 떼면 글로 시킨다', () => {
    held(999)
    held(2999)
    expect(peekMode()).toBe('idle')
    held(3000)
    expect(peekMode()).toBe('called')
    released()
    expect(peekMode()).toBe('form')
  })
  it('나온 뒤 3초 더 누르고 있으면 보이스 모드고, 손을 떼도 그대로다', () => {
    held(3000)
    held(5999)
    expect(peekMode()).toBe('called')
    held(6000)
    expect(peekMode()).toBe('voice')
    released()
    held(9000)
    expect(peekMode()).toBe('voice')
  })
  it('보이스 모드를 끄면 아무리 눌러도 글로만 시킨다', () => {
    setHoldTimes({ showMs: 3000, voiceMs: null })
    held(3000)
    held(60_000)
    expect(peekMode()).toBe('called')
    released()
    expect(peekMode()).toBe('form')
  })
  it('나와 있다가 다른 키를 누르면 들어간다', () => {
    held(3000)
    interrupted()
    expect(peekMode()).toBe('idle')
  })
  it('글과 말 사이를 오간다', () => {
    held(3000)
    released()
    setMode('voice')
    expect(peekMode()).toBe('voice')
    held(3000)
    expect(peekMode()).toBe('voice')
    setMode('form')
    expect(peekMode()).toBe('form')
  })
})
