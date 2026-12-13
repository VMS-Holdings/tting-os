import { describe, expect, it } from 'vitest'
import {
  axisIntent,
  DRAG_SLOP,
  dragSheet,
  dragSwipe,
  keyboardInset,
  pullDistance,
  pullProgress,
  PULL_THRESHOLD,
  releaseSheet,
  releaseSwipe,
  rubberband,
  sheetOffsets,
  velocityOf,
} from '../src/lib/gesture'
import { subscribeKeyboardInset } from '../src/lib/mobile'

describe('끌기 기본', () => {
  it('rubberband 는 늘수록 덜 따라오고 dim 을 넘지 않는다', () => {
    expect(rubberband(0, 100)).toBe(0)
    expect(rubberband(-5, 100)).toBe(0)
    expect(rubberband(50, 100)).toBeLessThan(50)
    expect(rubberband(10_000, 100)).toBeLessThan(100)
    expect(rubberband(100, 100)).toBeGreaterThan(rubberband(50, 100))
  })
  it('속도는 마지막 100ms 표본으로', () => {
    expect(velocityOf([])).toBe(0)
    expect(velocityOf([{ t: 0, v: 0 }])).toBe(0)
    // 오래된 표본(0ms)은 빼고 100~200ms 사이 200px → 2px/ms
    expect(velocityOf([{ t: 0, v: 0 }, { t: 100, v: 0 }, { t: 150, v: 100 }, { t: 200, v: 200 }])).toBe(2)
  })
  it('방향은 DRAG_SLOP 을 넘어야 정해진다', () => {
    expect(axisIntent(DRAG_SLOP - 1, 0)).toBeNull()
    expect(axisIntent(12, 3)).toBe('x')
    expect(axisIntent(-2, -15)).toBe('y')
  })
})

describe('바텀 시트 snap', () => {
  const sheetH = 780
  const viewH = 844
  const pts = sheetOffsets(sheetH, viewH)
  const base = { sheetH, viewH, snaps: ['half', 'full'] as const, dismissible: true }

  it('half 는 보이는 높이의 절반이 올라온 자리', () => {
    expect(pts.full).toBe(0)
    expect(sheetH - pts.half).toBe(viewH / 2)
    expect(sheetOffsets(300, 844).half).toBe(0)
  })
  it('다 올라온 위로 끌면 저항, 시트 높이 밑으로는 안 간다', () => {
    expect(dragSheet(0, -100, sheetH)).toBeGreaterThan(-100)
    expect(dragSheet(0, -100, sheetH)).toBeLessThan(0)
    expect(dragSheet(pts.half, 5000, sheetH)).toBe(sheetH)
    expect(dragSheet(pts.half, -50, sheetH)).toBe(pts.half - 50)
  })
  it('천천히 놓으면 가까운 snap', () => {
    expect(releaseSheet({ ...base, offset: 40, velocity: 0 })).toBe('full')
    expect(releaseSheet({ ...base, offset: pts.half - 30, velocity: 0 })).toBe('half')
    expect(releaseSheet({ ...base, offset: sheetH - 60, velocity: 0 })).toBe('close')
  })
  it('던지면 속도 방향으로', () => {
    expect(releaseSheet({ ...base, offset: pts.half, velocity: -2 })).toBe('full')
    // full 에서 아래로 던지면 닫지 않고 half
    expect(releaseSheet({ ...base, offset: 20, velocity: 1.2 })).toBe('half')
    // 가장 낮은 자리(half)에서 아래로 던지면 닫기
    expect(releaseSheet({ ...base, offset: pts.half + 10, velocity: 0.8 })).toBe('close')
  })
  it('닫을 수 없으면 snap 만, snap 이 하나면 그 자리', () => {
    expect(releaseSheet({ ...base, dismissible: false, offset: sheetH - 10, velocity: 3 })).toBe('half')
    expect(releaseSheet({ ...base, snaps: ['full'], offset: 300, velocity: 0 })).toBe('full')
    expect(releaseSheet({ ...base, snaps: ['full'], offset: 30, velocity: 0.9 })).toBe('close')
  })
})

describe('쓸어 여는 줄', () => {
  const width = 144
  it('오른쪽으로는 열리지 않고, 동작 폭을 넘으면 저항', () => {
    expect(dragSwipe(0, 40, width)).toBe(0)
    expect(dragSwipe(0, -60, width)).toBe(-60)
    const far = dragSwipe(0, -400, width)
    expect(far).toBeLessThan(-width)
    expect(far).toBeGreaterThan(-400)
    expect(dragSwipe(-width, 30, width)).toBe(-width + 30)
  })
  it('절반을 넘기거나 왼쪽으로 던지면 열림', () => {
    expect(releaseSwipe({ offset: -(width / 2 + 1), velocity: 0, width })).toBe(true)
    expect(releaseSwipe({ offset: -(width / 2 - 1), velocity: 0, width })).toBe(false)
    expect(releaseSwipe({ offset: -20, velocity: -0.9, width })).toBe(true)
    expect(releaseSwipe({ offset: -130, velocity: 0.9, width })).toBe(false)
    expect(releaseSwipe({ offset: -50, velocity: 0, width: 0 })).toBe(false)
  })
})

describe('당겨서 새로고침', () => {
  it('위로 끌면 0, 당길수록 덜 내려오고 진행은 0~1', () => {
    expect(pullDistance(-30)).toBe(0)
    expect(pullDistance(100)).toBeLessThan(100)
    expect(pullProgress(0)).toBe(0)
    expect(pullProgress(PULL_THRESHOLD)).toBe(1)
    expect(pullProgress(PULL_THRESHOLD * 3)).toBe(1)
    // 손가락으로 대략 두 배 당기면 걸린다
    expect(pullProgress(pullDistance(PULL_THRESHOLD * 2))).toBe(1)
  })
})

describe('키보드 높이', () => {
  it('visualViewport 가 줄어든 만큼, 도구 막대 정도의 차이는 0', () => {
    expect(keyboardInset(844, 844, 0)).toBe(0)
    expect(keyboardInset(844, 800, 0)).toBe(0)
    expect(keyboardInset(844, 508, 0)).toBe(336)
    // 페이지가 밀려 올라가 offsetTop 이 생긴 경우
    expect(keyboardInset(844, 508, 120)).toBe(216)
  })

  it('subscribeKeyboardInset 은 처음 값과 바뀐 값만 알리고 끊을 수 있다', () => {
    const vv = Object.assign(new EventTarget(), { height: 844, offsetTop: 0 })
    const host = { innerHeight: 844, visualViewport: vv }
    const seen: number[] = []
    const off = subscribeKeyboardInset(host, (n) => seen.push(n))
    vv.height = 500
    vv.dispatchEvent(new Event('resize'))
    vv.dispatchEvent(new Event('scroll'))
    vv.height = 844
    vv.dispatchEvent(new Event('resize'))
    off()
    vv.height = 400
    vv.dispatchEvent(new Event('resize'))
    expect(seen).toEqual([0, 344, 0])
  })

  it('visualViewport 가 없으면 0 한 번', () => {
    const seen: number[] = []
    subscribeKeyboardInset({ innerHeight: 800 }, (n) => seen.push(n))()
    expect(seen).toEqual([0])
  })
})
