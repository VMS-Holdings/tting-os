import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { doubleTap, holdDown, holdFromDesk, holdUp, isHoldKey, TAP_GAP_MS, watchHold } from './hold'

const key = (key: string, more: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey' | 'repeat', boolean>> = {}) => ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...more })

describe('hold', () => {
  it('짧게 두 번 누르면 두 번째를 뗄 때 부른다', () => {
    const t = doubleTap()
    t.down(0)
    expect(t.up(90, 90)).toBe(false)
    t.down(300)
    expect(t.up(80, 380)).toBe(true)
    // 세 번째는 새 첫 번째다
    t.down(500)
    expect(t.up(80, 580)).toBe(false)
  })
  it('길게 눌렀거나, 사이가 멀거나, 끊기면 처음부터', () => {
    const t = doubleTap()
    t.down(0)
    expect(t.up(90, 90)).toBe(false)
    t.down(100)
    expect(t.up(400, 500)).toBe(false)
    t.down(550)
    expect(t.up(90, 640)).toBe(false)
    t.down(1100)
    expect(t.up(90, 1190)).toBe(false)
    t.down(1300)
    expect(t.up(90, 1390)).toBe(true)
    t.down(2000)
    t.up(90, 2090)
    t.cancel()
    t.down(2200)
    expect(t.up(90, 2290)).toBe(false)
  })
  it('Ctrl 을 혼자 눌렀을 때만', () => {
    expect(isHoldKey(key('Control', { ctrlKey: true }))).toBe(true)
    expect(isHoldKey(key('Meta', { metaKey: true }))).toBe(false)
    expect(isHoldKey(key('Control', { ctrlKey: true, metaKey: true }))).toBe(false)
    expect(isHoldKey(key('Control', { ctrlKey: true, altKey: true }))).toBe(false)
    expect(isHoldKey(key('Control', { ctrlKey: true, shiftKey: true }))).toBe(false)
    expect(isHoldKey(key('Control', { ctrlKey: true, repeat: true }))).toBe(false)
    expect(isHoldKey(key('k', { ctrlKey: true }))).toBe(false)
  })
})

// 앱이 맨 앞인데 앱 창이 키 입력을 받지 않으면 누름을 데스크톱이 알린다. 앱 창이 스스로 센 것과 하나로 센다
describe('데스크톱이 앱 창에 알린 누름', () => {
  let now = 0
  let called = 0
  let on = true
  let stop = () => {}
  beforeEach(() => {
    now = 1000
    called = 0
    on = true
    vi.stubGlobal('window', new EventTarget())
    vi.stubGlobal('document', new EventTarget())
    vi.spyOn(performance, 'now').mockImplementation(() => now)
    stop = watchHold({ on: () => on, twice: () => void called++ })
  })
  afterEach(() => {
    stop()
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })
  const wait = (ms: number) => void (now += ms)
  const own = () => (holdDown(), wait(80), holdUp())
  const desk = () => (holdFromDesk('down', 0), wait(80), holdFromDesk('up', 80))

  it('두 번이면 한 번 부르고, 그때만 true 다', () => {
    expect(desk()).toBe(false)
    wait(100)
    expect(desk()).toBe(true)
    expect(called).toBe(1)
    wait(100)
    expect(desk()).toBe(false)
    expect(called).toBe(1)
  })
  it('앱 창이 센 누름과 이어서 두 번이면 한 번만 부른다', () => {
    desk()
    wait(100)
    own()
    expect(called).toBe(1)
    wait(1000)
    own()
    wait(100)
    expect(desk()).toBe(true)
    expect(called).toBe(2)
  })
  it('끊겼다고 알리거나 앱 창이 포커스를 잃으면 앞에서 센 것을 버린다', () => {
    desk()
    holdFromDesk('cancel', 0)
    desk()
    expect(called).toBe(0)
    window.dispatchEvent(new Event('blur'))
    desk()
    expect(called).toBe(0)
  })
  it('「두 번 눌러 부르기」를 끄면 세지 않는다', () => {
    on = false
    desk()
    desk()
    on = true
    desk()
    expect(called).toBe(0)
  })
  it('속성: 어디서 세든 부른 수는 두 번 누름의 수를 넘지 않고, 이어진 누름이 없으면 부르지 않는다', () => {
    let seed = 7
    const next = (n: number) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n
    for (let run = 0; run < 300; run++) {
      wait(5000)
      called = 0
      let chain = 0
      let most = 0
      for (let i = 0; i < 12; i++) {
        const gap = next(3) === 0 ? TAP_GAP_MS + 1 + next(500) : next(TAP_GAP_MS)
        const cut = next(5) === 0
        if (cut) holdFromDesk('cancel', 0)
        wait(gap)
        chain = cut || gap > TAP_GAP_MS ? 1 : chain + 1
        if (chain === 2) (most++, (chain = 0))
        if (next(2)) own()
        else desk()
        expect(called).toBe(most)
      }
    }
  })
})
