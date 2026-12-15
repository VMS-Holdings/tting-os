import { describe, expect, it, vi } from 'vitest'
import { handleShellActions, onCommand, queueCommand, sendCommand, shellAction } from './actions'

describe('셸 동작과 화면 명령', () => {
  it('세 단추는 걸어 둔 함수로 간다', () => {
    const got: string[] = []
    handleShellActions((a) => got.push(a))
    shellAction('search')
    shellAction('new_task')
    expect(got).toEqual(['search', 'new_task'])
  })
  it('받을 화면이 없으면 보내지 않고, 기다리던 명령은 화면이 준비되면 한 번만 간다', () => {
    expect(sendCommand('merge')).toBe(false)
    queueCommand('merge')
    const take = vi.fn((c: string) => c === 'merge')
    const off = onCommand(take)
    expect(take).toHaveBeenCalledTimes(1)
    const again = vi.fn(() => true)
    onCommand(again)()
    expect(again).not.toHaveBeenCalled()
    off()
  })
  it('다른 명령을 받는 화면에는 가지 않는다', () => {
    const off = onCommand((c) => c === 'merge')
    expect(sendCommand('new_task')).toBe(false)
    expect(sendCommand('merge')).toBe(true)
    off()
  })
})
