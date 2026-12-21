// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { DragTabs } from '../src/components/tabs'
import { type DropZone, endPaneDrag, type PaneDrag, paneDragProps, usePaneDrag, usePaneDrop } from '../src/lib/pane-drag'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

let root: Root
let box: HTMLElement
/** jsdom 은 자리를 재지 않는다: 마우스 아래의 요소를 시험이 정한다 */
let under: Element | null = null
beforeEach(() => {
  vi.useFakeTimers()
  box = document.body.appendChild(document.createElement('div'))
  root = createRoot(box)
  under = null
  document.elementFromPoint = () => under
  HTMLElement.prototype.setPointerCapture = vi.fn()
})
afterEach(() => {
  act(() => void vi.runAllTimers())
  act(() => root.unmount())
  act(() => endPaneDrag())
  box.remove()
  vi.useRealTimers()
})

const ghost = () => document.querySelector<HTMLElement>('[data-pane-ghost]')
const q = (testid: string) => box.querySelector<HTMLElement>(`[data-testid=${testid}]`)!
/** jsdom 의 MouseEvent 로 포인터 이벤트를 낸다 (pointerId · isPrimary 만 더한다) */
function pointer(el: EventTarget, type: string, x = 0, y = 0) {
  const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0 })
  Object.defineProperties(e, { pointerId: { value: 1 }, isPrimary: { value: true } })
  act(() => void el.dispatchEvent(e))
  return e
}

function Seen({ into }: { into: { open?: string } }) {
  into.open = usePaneDrag()?.open
  return null
}
function Target({ on = true, zones, got }: { on?: boolean; zones?: boolean; got: (zone: DropZone, drag: PaneDrag) => void }) {
  const { ref, zone } = usePaneDrop<HTMLDivElement>(on, got, zones)
  return <div ref={ref} data-testid="target" data-zone={zone ?? undefined} />
}
/** 놓을 곳의 크기: 가장자리와 가운데를 가르는 데 쓴다 */
const sized = (el: HTMLElement) => (el.getBoundingClientRect = () => ({ left: 100, top: 100, width: 400, height: 200 }) as DOMRect)

describe('끌어서 칸에 놓기', () => {
  it('조금 움직인 뒤에야 끌기가 되고, 이름을 적은 카드가 마우스를 따라가며, 놓은 곳에 자리와 실은 값을 전한다', () => {
    const seen: { open?: string } = {}
    const got = vi.fn()
    act(() =>
      root.render(
        <>
          <div data-testid="card" {...paneDragProps('files:S1', { title: 'report.md', hint: 'Drop on a pane', detail: 'F2' })} />
          <Target zones got={got} />
          <Seen into={seen} />
        </>,
      ),
    )
    sized(q('target'))
    pointer(q('card'), 'pointerdown', 10, 20)
    pointer(window, 'pointermove', 12, 22)
    expect(seen.open).toBeUndefined()
    expect(ghost()).toBeNull()

    pointer(window, 'pointermove', 30, 40)
    expect(seen.open).toBe('files:S1')
    expect(document.documentElement.dataset.paneDragging).toBe('')
    expect(ghost()?.textContent).toBe('report.mdDrop on a pane')
    expect(ghost()?.style.transform).toContain('translate(44px, 54px)')

    // 놓을 곳 가운데 → 오른쪽 가장자리
    under = q('target')
    pointer(window, 'pointermove', 300, 200)
    expect(q('target').dataset.zone).toBe('center')
    pointer(window, 'pointermove', 480, 200)
    expect(q('target').dataset.zone).toBe('right')
    expect(ghost()?.style.transform).toContain('translate(494px, 214px)')

    pointer(window, 'pointerup', 480, 200)
    expect(got).toHaveBeenCalledWith('right', { open: 'files:S1', title: 'report.md', hint: 'Drop on a pane', detail: 'F2' })
    expect(seen.open).toBeUndefined()
    expect(ghost()).toBeNull()
    expect(q('target').dataset.zone).toBeUndefined()
    expect(document.documentElement.dataset.paneDragging).toBeUndefined()
  })

  it('끌고 나서 뗄 때의 click 은 삼키고, 움직이지 않고 뗀 click 은 그대로 둔다', () => {
    const click = vi.fn()
    act(() => root.render(<div data-testid="card" onClick={click} {...paneDragProps('run:R1', { title: 'Run A' })} />))
    pointer(q('card'), 'pointerdown', 10, 10)
    pointer(window, 'pointermove', 60, 60)
    pointer(window, 'pointerup', 60, 60)
    act(() => q('card').click())
    expect(click).not.toHaveBeenCalled()

    pointer(q('card'), 'pointerdown', 10, 10)
    pointer(window, 'pointerup', 10, 10)
    act(() => q('card').click())
    expect(click).toHaveBeenCalledTimes(1)
  })

  it('놓을 곳 밖에서 떼거나 Esc 를 누르면 아무 일도 없다', () => {
    const got = vi.fn()
    act(() =>
      root.render(
        <>
          <div data-testid="card" {...paneDragProps('chat:S1', { title: 'A chat' })} />
          <Target got={got} />
        </>,
      ),
    )
    pointer(q('card'), 'pointerdown', 10, 10)
    pointer(window, 'pointermove', 60, 60)
    pointer(window, 'pointerup', 60, 60)
    expect(got).not.toHaveBeenCalled()

    act(() => void vi.runAllTimers())
    pointer(q('card'), 'pointerdown', 10, 10)
    under = q('target')
    pointer(window, 'pointermove', 60, 60)
    expect(q('target').dataset.zone).toBe('center')
    act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })))
    expect(ghost()).toBeNull()
    pointer(window, 'pointerup', 60, 60)
    expect(got).not.toHaveBeenCalled()
  })

  it('받지 않는 곳에는 놓이지 않는다', () => {
    const got = vi.fn()
    act(() =>
      root.render(
        <>
          <div data-testid="card" {...paneDragProps('chat:S1', { title: 'A chat' })} />
          <Target on={false} got={got} />
        </>,
      ),
    )
    pointer(q('card'), 'pointerdown', 10, 10)
    under = q('target')
    pointer(window, 'pointermove', 60, 60)
    expect(q('target').dataset.zone).toBeUndefined()
    pointer(window, 'pointerup', 60, 60)
    expect(got).not.toHaveBeenCalled()
  })

  it('안의 단추에서 시작한 누르기는 바깥을 끌지 않고, 안에 끌 수 있는 것이 있으면 그것이 끌린다', () => {
    const seen: { open?: string } = {}
    act(() =>
      root.render(
        <>
          <div data-testid="head" {...paneDragProps('run:R1', { title: 'Run A' })}>
            <button type="button" data-testid="split">
              Split
            </button>
            <button type="button" data-testid="tab" {...paneDragProps('run:R2', { title: 'Run B' })}>
              Run B
            </button>
          </div>
          <Seen into={seen} />
        </>,
      ),
    )
    pointer(q('split'), 'pointerdown', 10, 10)
    pointer(window, 'pointermove', 60, 60)
    expect(seen.open).toBeUndefined()
    pointer(window, 'pointerup', 60, 60)

    pointer(q('tab'), 'pointerdown', 10, 10)
    pointer(window, 'pointermove', 60, 60)
    expect(seen.open).toBe('run:R2')
    pointer(window, 'pointerup', 60, 60)

    act(() => void vi.runAllTimers())
    pointer(q('head'), 'pointerdown', 10, 10)
    pointer(window, 'pointermove', 60, 60)
    expect(seen.open).toBe('run:R1')
    pointer(window, 'pointerup', 60, 60)
  })
})

describe('끌 수 있는 탭', () => {
  const tabs = [
    { value: 'a', label: 'Run A' },
    { value: 'b', label: 'Run B', drag: paneDragProps('run:b', { title: 'Run B' }) },
  ]
  const tab = (name: string) => [...box.querySelectorAll<HTMLElement>('[role=tab]')].find((e) => e.textContent === name)!

  it('누르는 순간에는 바뀌지 않고 눌렀다 떼면 바뀐다: 끌기 시작이 탭을 바꾸지 않는다', () => {
    const onChange = vi.fn()
    act(() => root.render(<DragTabs aria-label="Runs" value="a" onChange={onChange} tabs={tabs} />))
    expect(tab('Run A').getAttribute('aria-selected')).toBe('true')
    expect(tab('Run B').dataset.paneDrag).toBe('run:b')
    pointer(tab('Run B'), 'pointerdown', 10, 10)
    act(() => void tab('Run B').dispatchEvent(new MouseEvent('mousedown', { bubbles: true })))
    pointer(window, 'pointermove', 60, 60)
    pointer(window, 'pointerup', 60, 60)
    act(() => tab('Run B').click())
    expect(onChange).not.toHaveBeenCalled()
    act(() => void vi.runAllTimers())
    act(() => tab('Run B').click())
    expect(onChange).toHaveBeenCalledWith('b')
    // 이미 고른 탭을 다시 눌러도 알리지 않는다
    act(() => tab('Run A').click())
    expect(onChange).toHaveBeenCalledTimes(1)
  })

  it('화살표 키로 옆 탭을 고른다', () => {
    const onChange = vi.fn()
    act(() => root.render(<DragTabs aria-label="Runs" value="a" onChange={onChange} tabs={tabs} />))
    act(() => void tab('Run A').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true })))
    expect(onChange).toHaveBeenLastCalledWith('b')
  })
})
