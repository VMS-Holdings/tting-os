// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const call = vi.hoisted(() => vi.fn(async (_method: string, _args: unknown) => ({ ok: true })))
vi.mock('../../api', async (orig) => ({ ...(await orig<typeof import('../../api')>()), call }))

import { emitLocal } from '../../api'
import type { ChatEvent } from '../../api-types'
import { seeingSessions } from '../../parts/live'
import { useSeen } from './seen'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
function Probe(p: { session?: string | null; seeing: boolean }) {
  useSeen(p.session, p.seeing)
  return null
}
const show = (p: { session?: string | null; seeing: boolean }) => act(async () => root.render(React.createElement(Probe, p)))
const chat = (e: ChatEvent) => act(async () => emitLocal({ kind: 'chat', data: e }))
const done = (sessionId: string): ChatEvent => ({ type: 'done', sessionId, text: '', costUsd: 0, isError: false, subtype: null, continues: false })

beforeEach(() => {
  call.mockClear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

describe('할 일 대화의 읽음 (#172)', () => {
  it('방을 열 때 한 번, 보고 있는 동안 답이 끝날 때마다 chat.seen 을 부른다', async () => {
    await show({ session: 'S1', seeing: true })
    expect(call.mock.calls).toEqual([['chat.seen', { session: 'S1' }]])

    // 글이 흐르는 동안에는 부르지 않는다
    await chat({ type: 'turn', sessionId: 'S1' })
    await chat({ type: 'text', sessionId: 'S1', text: 'a' })
    await show({ session: 'S1', seeing: true })
    expect(call).toHaveBeenCalledTimes(1)

    await chat(done('S1'))
    expect(call).toHaveBeenCalledTimes(2)
    expect(call.mock.calls[1]).toEqual(['chat.seen', { session: 'S1' }])

    // 다른 방의 답은 이 방의 읽음이 아니다
    await chat(done('S2'))
    expect(call).toHaveBeenCalledTimes(2)
  })

  it('가려져 있는 동안 끝난 답은 읽음으로 남기지 않고, 다시 보일 때 남긴다', async () => {
    await show({ session: 'S1', seeing: false })
    await chat(done('S1'))
    expect(call).not.toHaveBeenCalled()

    await show({ session: 'S1', seeing: true })
    expect(call.mock.calls).toEqual([['chat.seen', { session: 'S1' }]])
  })

  it('읽음을 남기지 못해도 화면은 그대로다', async () => {
    call.mockRejectedValueOnce(new Error('unavailable'))
    await show({ session: 'S1', seeing: true })
    await chat(done('S1'))
    expect(call).toHaveBeenCalledTimes(2)
  })

  it('대화가 아직 없는 방은 부르지 않고, 대화가 생기면 부른다', async () => {
    await show({ session: null, seeing: true })
    expect(call).not.toHaveBeenCalled()
    await show({ session: 'S9', seeing: true })
    expect(call.mock.calls).toEqual([['chat.seen', { session: 'S9' }]])
  })

  it('보이는 동안만 보고 있는 대화로 알린다: side navigation 이 그 대화의 「답 옴」을 세지 않는다 (#363)', async () => {
    await show({ session: 'S1', seeing: true })
    expect([...seeingSessions()]).toEqual(['S1'])
    // 가려지면 내린다
    await show({ session: 'S1', seeing: false })
    expect([...seeingSessions()]).toEqual([])
    // 다른 방으로 바꾸면 앞의 방은 내린다
    await show({ session: 'S1', seeing: true })
    await show({ session: 'S2', seeing: true })
    expect([...seeingSessions()]).toEqual(['S2'])
    await act(async () => root.render(null))
    expect([...seeingSessions()]).toEqual([])
  })
})
