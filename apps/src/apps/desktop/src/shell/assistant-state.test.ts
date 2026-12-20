import { afterEach, describe, expect, it } from 'vitest'
import { dismiss, peekMode, setMode, summon, talkIn } from './assistant-state'

describe('assistant-state', () => {
  afterEach(() => dismiss())
  it('부르면 바로 글로 시킨다', () => {
    summon()
    expect(peekMode()).toBe('form')
  })
  it('나와 있을 때 다시 불러도 쓰던 대화 · 보이스 모드를 그대로 둔다', () => {
    summon()
    talkIn('S1')
    setMode('voice')
    summon()
    expect(peekMode()).toBe('voice')
  })
  it('글과 말 사이를 오간다', () => {
    summon()
    setMode('voice')
    expect(peekMode()).toBe('voice')
    setMode('form')
    expect(peekMode()).toBe('form')
    dismiss()
    expect(peekMode()).toBe('idle')
  })
})
