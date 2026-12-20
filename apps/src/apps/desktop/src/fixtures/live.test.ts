// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import chat from './chat'
import runs from './runs'

const kind = (ref: string) => runs['runs.live']({}).items.find((l) => l.ref === ref)?.kind

afterEach(() => vi.useRealTimers())

describe('할 일 대화의 안 읽은 답 (고정 자료)', () => {
  it('답이 와 있는 할 일은 방을 열 때까지 「답 옴」이고, heading 의 작업과 내 차례에는 들지 않는다', () => {
    expect(kind('#T1004')).toBe('answered')
    // 내 답을 기다리는 것이 더 급하다
    expect(kind('#T1001')).toBe('approval')
    expect(runs['app.live']({}).items.some((i) => 'task' in i.route && i.route.task === '#T1004')).toBe(false)
    expect(runs['app.my_turn']({}).items.some((i) => i.task === '#T1004')).toBe(false)

    chat['chat.seen']({ session: 'S3008' })
    expect(kind('#T1004')).toBeUndefined()
  })

  it('답하는 동안은 「작업 중」, 답이 끝나면 「답 옴」이다', () => {
    vi.useFakeTimers()
    const room = chat['chat.create']({ task: '#T1003' })
    chat['chat.send']({ session: room.id, text: 'Which scopes can go?' })
    expect(kind('#T1003')).toBe('working')
    vi.runAllTimers()
    expect(kind('#T1003')).toBe('answered')
    chat['chat.seen']({ session: room.id })
    expect(kind('#T1003')).toBeUndefined()
  })
})
