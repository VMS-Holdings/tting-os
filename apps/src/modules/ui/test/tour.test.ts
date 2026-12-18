// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TourCard } from '../src/components/tour'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
const PAD = 6

const rect = (x: number, y: number, width: number, height: number) => ({ x, y, width, height, left: x, top: y, right: x + width, bottom: y + height }) as DOMRect
/** jsdom 은 자리를 재지 않는다. 대상의 자리를 정해 둔다 */
function place(name: string, at: DOMRect): HTMLElement {
  const el = document.body.appendChild(document.createElement('div'))
  el.dataset.tour = name
  el.getBoundingClientRect = () => at
  return el
}
const spot = () => document.querySelector<HTMLElement>('[data-tour-overlay] .outline-accent')
const cover = () => document.querySelector<HTMLElement>('[data-tour-overlay] > .bg-spotlight')
const box = (el: HTMLElement | null) => el && [el.style.left, el.style.top, el.style.width, el.style.height].map((v) => Number.parseFloat(v))
const around = (r: DOMRect) => [r.x - PAD, r.y - PAD, r.width + PAD * 2, r.height + PAD * 2]

let root: Root
let host: HTMLElement
const show = (target: string | null, locate?: (target: string) => DOMRect | null) =>
  act(async () =>
    root.render(React.createElement(TourCard, { target, locate, title: target ?? 'welcome', body: '', progress: '', nextLabel: 'Next', backLabel: 'Back', skipLabel: 'Skip', onNext() {}, onSkip() {} })),
  )
/** 다음 재기(150ms)까지 흘려보낸다 */
const tick = () => act(async () => void vi.advanceTimersByTime(150))

beforeEach(() => {
  vi.useFakeTimers()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  document.body.replaceChildren()
  vi.useRealTimers()
})

describe('둘러보기의 비추는 칸', () => {
  it('대상이 없는 단계는 아무것도 비추지 않는다 (앞 단계에서 잰 자리를 이어 쓰지 않는다)', async () => {
    const a = rect(100, 200, 300, 50)
    place('a', a)
    await show('a')
    expect(box(spot())).toEqual(around(a))
    expect(cover()).toBeNull()

    await show('missing')
    expect(spot()).toBeNull()
    expect(cover()).not.toBeNull()
    await tick()
    expect(spot()).toBeNull()

    await show(null)
    expect(spot()).toBeNull()
    expect(cover()).not.toBeNull()
  })

  it('대상이 늦게 그려지면 덮개를 옮기지 않고 그 자리에 새 칸을 놓는다 (#171: 덮개에서 transition 으로 옮겨 오면 창 왼쪽 위에서 시작한다)', async () => {
    await show('late')
    const before = cover()
    expect(before).not.toBeNull()
    expect(spot()).toBeNull()

    const at = rect(388, 727, 720, 97)
    place('late', at)
    await tick()
    expect(box(spot())).toEqual(around(at))
    expect(spot()).not.toBe(before)
    expect(before?.isConnected).toBe(false)
    expect(cover()).toBeNull()
  })

  it('단계가 바뀌면 비추는 칸을 새 대상 자리에 새로 놓는다 (앞 단계의 자리에서 옮겨 오지 않는다)', async () => {
    const a = rect(10, 20, 100, 30)
    const b = rect(500, 400, 200, 60)
    place('a', a)
    place('b', b)
    await show('a')
    const first = spot()
    await show('b')
    expect(box(spot())).toEqual(around(b))
    expect(spot()).not.toBe(first)
    expect(first?.isConnected).toBe(false)
  })

  it('같은 대상이 움직이면 같은 칸이 따라간다', async () => {
    let at = rect(10, 20, 100, 30)
    place('a', at).getBoundingClientRect = () => at
    await show('a')
    const first = spot()
    at = rect(40, 80, 160, 30)
    await tick()
    expect(spot()).toBe(first)
    expect(box(spot())).toEqual(around(at))
  })

  it('플러그인 칸 안의 대상은 칸이 자리를 알린 뒤에 비춘다', async () => {
    const at = rect(240, 528, 640, 216)
    let told: DOMRect | null = null
    const locate = (name: string) => (name === 'in-frame' ? told : null)
    await show('in-frame', locate)
    expect(spot()).toBeNull()
    told = at
    await tick()
    expect(box(spot())).toEqual(around(at))
    told = null
    await tick()
    expect(spot()).toBeNull()
  })

  it('돌아온 단계의 대상이 그사이 사라졌으면 예전 자리를 비추지 않는다', async () => {
    const el = place('a', rect(10, 20, 100, 30))
    await show('a')
    expect(spot()).not.toBeNull()
    await show(null)
    el.remove()
    await show('a')
    expect(spot()).toBeNull()
    expect(cover()).not.toBeNull()
  })
})
