// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const call = vi.hoisted(() => vi.fn())
// jsdom 에 없는 것: 화면 코드가 불러올 때, 편집기가 커서를 화면 안에 둘 때 쓴다
vi.hoisted(() => {
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList
  Range.prototype.getBoundingClientRect ??= () => new DOMRect()
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
})
vi.mock('../../api', async (orig) => ({ ...(await orig<typeof import('../../api')>()), call }))

import type { Item } from '../../api-types'
import { t } from '../../i18n'
import { descDrafts, taskDesc } from './task-desc'
import { DraftActions, TaskDescription } from './TaskDescription'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

/** 답을 손으로 주는 서버 */
function server() {
  const writes: { ref: string; body: string; ok: (v?: string) => void; fail: () => void }[] = []
  const store = descDrafts<string>(
    (ref, body) => new Promise((res, rej) => writes.push({ ref, body, ok: () => res(body), fail: () => rej(new Error('offline')) })),
    (e) => (e as Error).message,
  )
  return { store, writes }
}
/** 이어진 약속이 모두 끝날 때까지 (타이머를 쓰지 않아 무작위 시험이 빠르다) */
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve()
}
const A = '#T1'

describe('설명의 쓰던 글', () => {
  it('바뀐 것이 없으면 저장하지 않고 닫는다', async () => {
    const { store, writes } = server()
    store.begin(A, 'old')
    store.change(A, 'x')
    store.change(A, 'old')
    await store.save(A)
    expect(writes).toHaveLength(0)
    expect(store.get(A)).toBeUndefined()
  })

  it('저장하면 닫고 저장된 것을 돌려준다. 다 지운 글도 저장한다', async () => {
    const { store, writes } = server()
    for (const body of ['new', '']) {
      store.begin(A, 'old')
      store.change(A, body)
      const done = store.save(A)
      expect(store.get(A)).toMatchObject({ text: body, saving: true })
      writes.at(-1)!.ok()
      expect(await done).toBe(body)
      expect(store.get(A)).toBeUndefined()
    }
    expect(writes.map((w) => w.body)).toEqual(['new', ''])
  })

  it('저장에 실패하면 글과 오류가 남고, 다시 저장하면 끝난다', async () => {
    const { store, writes } = server()
    store.begin(A, 'old')
    store.change(A, 'new')
    const done = store.save(A)
    writes[0]!.fail()
    expect(await done).toBeUndefined()
    expect(store.get(A)).toEqual({ text: 'new', from: 'old', error: 'offline' })
    const again = store.save(A)
    writes[1]!.ok()
    expect(await again).toBe('new')
    expect(store.get(A)).toBeUndefined()
  })

  it('저장하는 동안 더 쓰면 더 쓴 글을 들고 열어 둔다. 그동안의 저장 · 취소는 아무 일도 하지 않는다', async () => {
    const { store, writes } = server()
    store.begin(A, 'old')
    store.change(A, 'one')
    const first = store.save(A)
    store.change(A, 'one two')
    await store.save(A)
    store.cancel(A)
    store.leave(A)
    expect(writes).toHaveLength(1)
    writes[0]!.ok()
    expect(await first).toBe('one')
    expect(store.get(A)).toEqual({ text: 'one two', from: 'one' })
  })

  it('벗어나면 저장하지 않는다: 고친 글은 들고 있고, 고친 것이 없으면 닫는다', () => {
    const { store, writes } = server()
    store.begin(A, 'old')
    store.change(A, 'new')
    store.leave(A)
    expect(store.get(A)).toEqual({ text: 'new', from: 'old' })
    store.change(A, 'old')
    store.leave(A)
    expect(store.get(A)).toBeUndefined()
    expect(writes).toHaveLength(0)
  })

  it('무작위 순서에서도: 쓰던 글을 잃지 않고, 한 번에 하나만 저장하고, 누르지 않은 저장은 하지 않고, 같은 글을 다시 저장하지 않고, 다른 할 일과 섞이지 않는다', async () => {
    let seed = 11
    const rand = (n: number) => (seed = (seed * 48271) % 2147483647) % n
    for (let round = 0; round < 150; round++) {
      const { store, writes } = server()
      const refs = ['#T1', '#T2']
      /** 서버가 가진 글 · 마지막으로 친 글(취소하면 없다) */
      const onServer = new Map(refs.map((r) => [r, `old ${r}`]))
      const typed = new Map<string, string>()
      /** 저장을 누른 글 */
      const asked = new Set<string>()
      let answered = 0
      const live = () => writes.length - answered
      const answer = (ok: boolean) => {
        const w = writes[answered++]!
        expect(w.body).not.toBe(onServer.get(w.ref))
        // 저장을 누르지 않은 글은 서버로 가지 않는다
        expect(asked).toContain(`${w.ref}:${w.body}`)
        if (!ok) return w.fail()
        onServer.set(w.ref, w.body)
        w.ok()
      }
      for (let step = 0; step < 30; step++) {
        const ref = refs[rand(2)]!
        const op = rand(7)
        if (op === 0 && !store.get(ref)) store.begin(ref, onServer.get(ref)!)
        else if (op <= 2 && store.get(ref)) {
          typed.set(ref, `${step} ${ref}`)
          store.change(ref, typed.get(ref)!)
        } else if (op === 3) {
          asked.add(`${ref}:${store.get(ref)?.text}`)
          void store.save(ref)
        } else if (op === 4) store.leave(ref)
        else if (op === 5 && !store.get(ref)?.saving) {
          store.cancel(ref)
          typed.delete(ref)
        } else if (op === 6 && live()) answer(rand(3) > 0)
        await settle()
        const pending = writes.slice(answered).map((w) => w.ref)
        expect(new Set(pending).size).toBe(pending.length)
        for (const [r, text] of typed) expect([store.get(r)?.text, onServer.get(r)]).toContain(text)
      }
      // 모두 저장을 누르고 서버가 답하면 친 글이 서버에 있고 열린 칸이 없다
      for (let i = 0; i < 8; i++) {
        for (const r of refs) {
          asked.add(`${r}:${store.get(r)?.text}`)
          void store.save(r)
        }
        while (live()) answer(true)
        await settle()
      }
      for (const r of refs) expect(store.get(r)).toBeUndefined()
      for (const [r, text] of typed) expect(onServer.get(r)).toBe(text)
      const n = writes.length
      for (const r of refs) await store.save(r)
      expect(writes).toHaveLength(n)
    }
  })
})

describe('할 일 칸 안의 설명', () => {
  let root: Root
  let host: HTMLElement
  const saved = vi.fn()
  const item = (body: string | null, ref = '#T1') => ({ ref, title: 'a', body }) as Item
  const show = (it: Item) => act(async () => root.render(React.createElement('div', null, React.createElement(TaskDescription, { item: it, onSaved: saved }), React.createElement(DraftActions<Item>, { store: taskDesc, id: it.ref, onSaved: saved }))))
  const press = (label: string) => act(async () => [...host.querySelectorAll('button')].find((b) => b.textContent === label)!.click())
  const reader = () => host.querySelector<HTMLElement>('[data-testid="task-desc"]')
  const writer = () => host.querySelector<HTMLElement>('[data-rich-input]')
  const wait = (ms = 80) => act(async () => new Promise((r) => setTimeout(r, ms)))
  /** 편집기는 초점을 받고 다음 프레임에 한 번 더 확인한다: 사람은 그보다 빨리 칸을 벗어날 수 없다 */
  const begin = async () => {
    await act(async () => reader()!.click())
    await act(async () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))))
    expect(document.activeElement).toBe(writer() ?? document.body)
  }
  const type = (text: string) => act(async () => taskDesc.change('#T1', text))
  const key = (k: string, more: KeyboardEventInit = {}) => act(async () => writer()!.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more })))
  /** ProseMirror 는 Mac 이면 ⌘, 아니면 Ctrl 을 Mod 로 본다 */
  const MOD: KeyboardEventInit = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }

  beforeEach(() => {
    call.mockReset()
    call.mockImplementation(async (_m: string, a: { ref: string; body: string }) => item(a.body, a.ref))
    saved.mockReset()
    taskDesc.cancel('#T1')
    taskDesc.cancel('#T2')
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
  })
  afterEach(async () => {
    await act(async () => root.unmount())
    host.remove()
  })

  it('비어 있으면 안내 글이 보이고, 누르면 쓸 수 있다', async () => {
    await show(item(null))
    expect(reader()!.textContent).toBe(t('chat.desc_empty'))
    await begin()
    expect(writer()!.getAttribute('aria-label')).toBe(t('chat.field_body'))
    expect(reader()).toBeNull()
  })

  type End = 'save_button' | 'mod_enter' | 'cancel_button' | 'escape' | 'blur' | 'unmount' | 'window_blur'
  const finish = async (end: End) => {
    if (end === 'save_button') return press(t('common.save'))
    if (end === 'cancel_button') return press(t('common.cancel'))
    if (end === 'mod_enter') return key('Enter', MOD)
    if (end === 'escape') return key('Escape')
    if (end === 'unmount') return act(async () => root.render(null))
    if (end === 'blur') return act(async () => writer()!.blur())
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(false)
    await act(async () => writer()!.dispatchEvent(new FocusEvent('focusout', { bubbles: true })))
    await wait()
    focus.mockRestore()
  }

  // 바뀌는 것(끝내는 법 · 글 · 서버 · 그사이 다시 읽기)의 짝 조합
  it.each([
    ['save_button', 'same', 'ok', false],
    ['save_button', 'changed', 'fail', true],
    ['save_button', 'emptied', 'slow', false],
    ['mod_enter', 'same', 'fail', false],
    ['mod_enter', 'changed', 'ok', true],
    ['mod_enter', 'emptied', 'ok', true],
    ['cancel_button', 'same', 'slow', true],
    ['cancel_button', 'changed', 'ok', false],
    ['cancel_button', 'emptied', 'fail', false],
    ['escape', 'same', 'ok', false],
    ['escape', 'changed', 'slow', true],
    ['escape', 'emptied', 'fail', false],
    ['blur', 'same', 'ok', false],
    ['blur', 'changed', 'fail', true],
    ['blur', 'emptied', 'slow', false],
    ['unmount', 'same', 'ok', false],
    ['unmount', 'changed', 'fail', true],
    ['unmount', 'emptied', 'slow', false],
    ['window_blur', 'same', 'ok', false],
    ['window_blur', 'changed', 'fail', true],
    ['window_blur', 'emptied', 'slow', false],
    ['mod_enter', 'same', 'slow', false],
  ] as const)('%s · 글 %s · 서버 %s · 쓰는 동안 다시 읽기 %s', async (end, text, how, refresh) => {
    let answer = () => {}
    if (how === 'fail') call.mockRejectedValue(new Error('offline'))
    if (how === 'slow') call.mockImplementation((_m: string, a: { ref: string; body: string }) => new Promise((r) => (answer = () => r(item(a.body, a.ref)))))
    await show(item('old'))
    await begin()
    const want = text === 'same' ? 'old' : text === 'changed' ? 'new' : ''
    if (text !== 'same') await type(want)
    if (refresh) {
      // 서버 이벤트로 할 일을 다시 읽어도 쓰던 글을 덮지 않는다
      await show(item('changed elsewhere'))
      expect(taskDesc.get('#T1')?.text).toBe(want)
      expect(writer()!.textContent).toBe(want)
    }
    await finish(end)
    await wait()
    const asked = end === 'save_button' || end === 'mod_enter'
    const saves = asked && text !== 'same'
    // 저장을 기다리는 동안에는 글이 그대로 있다
    if (saves && how === 'slow') {
      expect(taskDesc.get('#T1')).toMatchObject({ text: want, saving: true })
      await act(async () => answer())
      await wait()
    }
    // 저장하라고 한 때만 저장한다
    expect(call.mock.calls).toEqual(saves ? [['app.update', { ref: '#T1', body: want }]] : [])
    if (saves && how === 'fail') {
      expect(taskDesc.get('#T1')?.text).toBe(want)
      expect(saved).not.toHaveBeenCalled()
      expect(writer()).not.toBeNull()
      expect(host.querySelector('[role="alert"]')!.textContent).toContain('offline')
      return
    }
    if (saves) expect(saved).toHaveBeenCalledWith(expect.objectContaining({ body: want }))
    // 벗어난 것은 끝낸 것이 아니다: 고친 글이 돌아와도 있다. 다른 앱으로 갔을 때는 고친 것이 없어도 열어 둔다
    const waits = end === 'window_blur' || ((end === 'blur' || end === 'unmount') && text !== 'same')
    if (end === 'unmount') await show(item('old'))
    expect(!!writer()).toBe(waits)
    expect(taskDesc.get('#T1')?.text).toBe(waits ? want : undefined)
  })

  it('단추를 누르고 있는 동안에는 닫지 않고, 뗀 뒤에 닫는다', async () => {
    await show(item('old'))
    await begin()
    const pointer = (type: string) => act(async () => void document.body.dispatchEvent(new Event(type, { bubbles: true })))
    await pointer('pointerdown')
    await act(async () => writer()!.blur())
    await wait(200)
    expect(writer()).not.toBeNull()
    await pointer('pointerup')
    await wait()
    expect(writer()).toBeNull()
    // 다른 곳을 누른 것이라 초점을 가져오지 않는다
    expect(document.activeElement).toBe(document.body)
  })

  it('한글을 조합하는 동안의 Esc 와 ⌘Enter 는 취소도 저장도 아니다', async () => {
    await show(item('old'))
    await begin()
    await type('한')
    for (const composing of [{ isComposing: true }, { keyCode: 229 }]) {
      await key('Escape', composing)
      await key('Enter', { ...MOD, ...composing })
    }
    await wait()
    expect(call).not.toHaveBeenCalled()
    expect(taskDesc.get('#T1')?.text).toBe('한')
    await key('Enter', MOD)
    await wait()
    expect(call).toHaveBeenCalledTimes(1)
  })

  it('링크를 누르거나 글을 끌어 고르면 편집기를 열지 않는다', async () => {
    const popup = vi.spyOn(window, 'open').mockReturnValue(null)
    await show(item('see [it](https://example.com/a) now'))
    await act(async () => host.querySelector('a')!.click())
    expect(writer()).toBeNull()
    expect(popup).toHaveBeenCalledWith('https://example.com/a', '_blank', expect.anything())
    popup.mockRestore()

    document.getSelection()!.selectAllChildren(reader()!)
    await begin()
    expect(writer()).toBeNull()
    document.getSelection()!.removeAllRanges()
    await begin()
    expect(writer()).not.toBeNull()
  })

  it('같은 할 일이 다른 화면에도 떠 있을 때, 쓰지 않는 쪽이 사라져도 쓰던 칸은 닫히지 않는다', async () => {
    const other = document.body.appendChild(document.createElement('div'))
    const second = createRoot(other)
    await show(item('old'))
    await act(async () => second.render(React.createElement(TaskDescription, { item: item('old'), onSaved: saved })))
    await begin()
    await type('half written')
    await act(async () => second.unmount())
    await wait()
    expect(call).not.toHaveBeenCalled()
    expect(writer()).not.toBeNull()
    other.remove()
  })

  it('저장하지 못한 채 방을 옮겼다 돌아오면 쓰던 글이 그대로 있고 다시 저장할 수 있다', async () => {
    call.mockRejectedValueOnce(new Error('offline'))
    await show(item('old'))
    await begin()
    await type('kept')
    await key('Enter', MOD)
    await wait()
    const at = (id: number, it: Item) => act(async () => root.render(React.createElement(TaskDescription, { key: id, item: it, onSaved: saved })))
    await at(2, item('other', '#T2'))
    await wait()
    expect(reader()!.textContent).toBe('other')
    await at(1, item('old'))
    expect(writer()!.textContent).toBe('kept')
    await act(async () => host.querySelector<HTMLButtonElement>('[role="alert"] button')!.click())
    await wait()
    expect(taskDesc.get('#T1')).toBeUndefined()
    expect(call).toHaveBeenLastCalledWith('app.update', { ref: '#T1', body: 'kept' })
  })
})
