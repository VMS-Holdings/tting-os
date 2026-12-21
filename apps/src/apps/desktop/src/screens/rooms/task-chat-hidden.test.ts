// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chatNews, HIDDEN_MAX, parseHidden, withHidden } from './task-chat-hidden'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
const KEY = 'tting-task-manager.task-chat-hidden'

describe('숨긴 할 일 목록', () => {
  it('못 읽는 값은 아무것도 숨기지 않은 것이다', () => {
    for (const raw of [null, '', '{', 'null', '3', '{"a":1}', '"#T1"']) expect(parseHidden(raw)).toEqual([])
    expect(parseHidden('["#T1", 2, null, "#T2"]')).toEqual(['#T1', '#T2'])
  })

  it('무작위로 숨기고 보여도: 마지막에 한 대로 남고, 두 번 해도 같고, 저장했다 읽어도 같고, 끝없이 늘지 않는다', () => {
    let seed = 7
    const rand = (n: number) => (seed = (seed * 48271) % 2147483647) % n
    let list: string[] = []
    const want = new Map<string, boolean>()
    for (let i = 0; i < 2000; i++) {
      const [task, on] = [`#T${rand(40)}`, rand(2) === 1]
      list = withHidden(list, task, on)
      want.set(task, on)
      expect(withHidden(list, task, on)).toEqual(list)
      expect(parseHidden(JSON.stringify(list))).toEqual(list)
      expect(new Set(list).size).toBe(list.length)
      for (const [t, hidden] of want) expect(list.includes(t)).toBe(hidden)
    }
    for (let i = 0; i < HIDDEN_MAX + 20; i++) list = withHidden(list, `#N${i}`, true)
    expect(list).toHaveLength(HIDDEN_MAX)
    expect(list.at(-1)).toBe(`#N${HIDDEN_MAX + 19}`)
  })
})

describe('숨긴 대화의 표시', () => {
  it('승인이 먼저고, 쓰는 중이면 아직 새 답이 아니고, 읽었으면 없다', () => {
    const news = (approvals: number, busy: boolean, unread: boolean) => chatNews({ approvals, busy, unread })
    for (const busy of [true, false]) for (const unread of [true, false]) expect(news(1, busy, unread)).toBe('approval')
    for (const unread of [true, false]) expect(news(0, true, unread)).toBe('working')
    expect(news(0, false, true)).toBe('answered')
    expect(news(0, false, false)).toBeNull()
  })
})

describe('화면이 함께 읽는다', () => {
  let root: Root
  let host: HTMLElement
  beforeEach(() => {
    vi.resetModules()
    localStorage.clear()
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
  })
  afterEach(async () => {
    await act(async () => root.unmount())
    host.remove()
  })
  /** 앱을 새로 켠 것처럼 모듈부터 다시 읽는다 */
  const start = async () => {
    vi.resetModules()
    const m = await import('./task-chat-hidden')
    const Probe = () => React.createElement('p', null, ['#T1', '#T2', undefined].map((r) => (m.useChatHidden(r) ? '1' : '0')).join(''))
    await act(async () => root.render(React.createElement(Probe)))
    return m
  }

  it.each([
    ['처음', null, '000'],
    ['이 할 일을 숨겼다', '["#T1"]', '100'],
    ['다른 할 일을 숨겼다', '["#T9"]', '000'],
    ['값이 깨졌다', '{[', '000'],
  ])('%s', async (_, raw, want) => {
    if (raw) localStorage.setItem(KEY, raw)
    await start()
    expect(host.textContent).toBe(want)
  })

  it('숨기면 곧바로 보이고, 앱을 다시 켜도 남고, 다른 할 일은 그대로다', async () => {
    const m = await start()
    await act(async () => m.hideChat('#T2', true))
    expect(host.textContent).toBe('010')
    const again = await start()
    expect(host.textContent).toBe('010')
    await act(async () => again.hideChat('#T2', false))
    expect(host.textContent).toBe('000')
    expect(localStorage.getItem(KEY)).toBe('[]')
  })

  it('저장할 수 없어도 이번 실행에는 기억한다', async () => {
    const m = await start()
    const set = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('quota')
    })
    await act(async () => m.hideChat('#T1', true))
    expect(host.textContent).toBe('100')
    set.mockRestore()
  })
})
