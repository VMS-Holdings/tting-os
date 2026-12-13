import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { debounce } from './debounce'

describe('debounce', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('마지막 값만 한 번 저장한다', () => {
    const save = vi.fn()
    const d = debounce(save, 700)
    d('a')
    vi.advanceTimersByTime(300)
    d('ab')
    vi.advanceTimersByTime(300)
    d('abc')
    expect(save).not.toHaveBeenCalled()
    expect(d.pending()).toBe(true)
    vi.advanceTimersByTime(700)
    expect(save).toHaveBeenCalledTimes(1)
    expect(save).toHaveBeenCalledWith('abc')
    expect(d.pending()).toBe(false)
  })

  it('flush 는 바로, cancel 은 버린다', () => {
    const save = vi.fn()
    const d = debounce(save, 700)
    d('x')
    d.flush()
    expect(save).toHaveBeenCalledWith('x')
    d('y')
    d.cancel()
    vi.advanceTimersByTime(1000)
    expect(save).toHaveBeenCalledTimes(1)
    d.flush()
    expect(save).toHaveBeenCalledTimes(1)
  })
})
