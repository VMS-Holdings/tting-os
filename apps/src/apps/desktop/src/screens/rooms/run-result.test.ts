// @vitest-environment jsdom
import { act, createElement } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Run } from '../../api-types'

const { reply } = vi.hoisted(() => {
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
  return { reply: vi.fn<(method: string, args: { run: string; text: string }) => Promise<unknown>>() }
})
vi.mock('../../shell/data', async (real) => ({ ...(await real<object>()), act: reply }))
const { RunResult } = await import('./RunResult')

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
let n = 0
const replied = vi.fn()
const open = async (count: number) => {
  const questions = Array.from({ length: count }, (_, i) => ({ question: `q${i + 1}`, why: 'w', assumed: 'a' }))
  const run = { id: `R${++n}`, summary: null, draft_body: null, questions } as unknown as Run
  await act(async () => root.render(createElement(RunResult, { run, report: null, onReplied: replied })))
}
const inputs = () => [...host.querySelectorAll('input')]
const type = (el: HTMLInputElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(el, value)
    el.dispatchEvent(new Event('input', { bubbles: true }))
  })
const enter = (el: HTMLElement) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
const texts = () => reply.mock.calls.map(([, a]) => a.text)

beforeEach(() => {
  reply.mockReset().mockResolvedValue({ ok: true })
  replied.mockReset()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

it('질문이 하나면 Enter 로 바로 답한다', async () => {
  await open(1)
  expect(host.querySelectorAll('button')).toHaveLength(1)
  await type(inputs()[0]!, ' yes ')
  await act(async () => enter(inputs()[0]!))
  expect(texts()).toEqual(['Q1: yes'])
  expect(replied).toHaveBeenCalledOnce()
})

it('여럿이면 다 적은 뒤의 Enter 가 한 번에 보내고, 거듭 눌러도 한 번만 간다', async () => {
  await open(2)
  await type(inputs()[1]!, 'b')
  await act(async () => enter(inputs()[1]!))
  expect(reply).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(inputs()[0])
  await type(inputs()[0]!, 'a')
  await act(async () => (enter(inputs()[0]!), enter(inputs()[0]!)))
  expect(texts()).toEqual(['Q1: a\nQ2: b'])
  expect(inputs().map((i) => i.value)).toEqual(['', ''])
})

it('보내지 못하면 적은 답이 남고 다시 보낼 수 있다', async () => {
  reply.mockResolvedValueOnce(undefined)
  await open(2)
  await type(inputs()[0]!, 'a')
  const send = () => act(async () => host.querySelector('button')!.click())
  await send()
  expect(inputs().map((i) => i.value)).toEqual(['a', ''])
  expect(replied).not.toHaveBeenCalled()
  await send()
  expect(replied).toHaveBeenCalledOnce()
  expect(texts()[1]).toBe(texts()[0])
})
