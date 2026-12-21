import { describe, expect, it } from 'vitest'
import { atBottom, holdPlace, placeShown, type Shape, stillFollows } from './follow'

const shape = (scrollTop: number, scrollHeight = 2000, clientHeight = 500): Shape => ({ scrollTop, scrollHeight, clientHeight })

describe('맨 아래를 계속 따라갈지', () => {
  // pairwise: 따라가는 중 × 움직인 쪽 × 상자 크기 × 맨 아래까지의 거리
  it.each([
    [true, 'up', 'same', 'near', true],
    [true, 'same', 'grew', 'far', true],
    [true, 'down', 'shrank', 'near', true],
    [false, 'up', 'grew', 'near', true],
    [false, 'same', 'same', 'far', false],
    [false, 'down', 'same', 'far', false],
    [false, 'same', 'shrank', 'near', true],
    [true, 'up', 'shrank', 'far', true],
    [true, 'down', 'grew', 'near', true],
    // 조합에 없던 핵심: 크기가 그대로인데 위로 갔다 = 내가 올렸다
    [true, 'up', 'same', 'far', false],
  ] as const)('%s · %s · %s · %s → %s', (following, moved, box, gap, want) => {
    const now = shape(2000 - 500 - (gap === 'near' ? 20 : 300))
    const was = shape(now.scrollTop + { up: 10, same: 0, down: -10 }[moved], 2000 + { same: 0, grew: -100, shrank: 100 }[box])
    expect(stillFollows(following, was, now)).toBe(want)
  })

  it('속성: 맨 아래면 늘 따라가고, 같은 자리의 이벤트는 아무것도 바꾸지 않는다', () => {
    for (let h = 500; h <= 1500; h += 100)
      for (let top = 0; top <= h - 500; top += 50)
        for (const following of [true, false]) {
          const now = shape(top, h)
          const once = stillFollows(following, now, now)
          expect(once).toBe(following || atBottom(now))
          expect(stillFollows(once, now, now)).toBe(once)
        }
  })
})

/** 세로로 쌓인 상자: 높이만 있는 가짜 요소 */
class Box {
  children: Box[] = []
  up: Box | null = null
  constructor(
    public h: number,
    kids: Box[] = [],
  ) {
    for (const k of kids) (k.up = this), this.children.push(k)
  }
  get height(): number {
    return this.children.length ? this.children.reduce((n, c) => n + c.height, 0) : this.h
  }
  get top(): number {
    if (!this.up) return -this.h
    return this.up.children.slice(0, this.up.children.indexOf(this)).reduce((n, c) => n + c.height, this.up.top)
  }
  getBoundingClientRect = () => ({ top: this.top, bottom: this.top + this.height })
  contains = (el: Box): boolean => el === this || (!!el.up && this.contains(el.up))
}
const el = (b: unknown) => b as Element
const view = el({ getBoundingClientRect: () => ({ top: 0, bottom: 500 }) })
/** `scrolled` 만큼 올라간 기록: 100px 줄 스무 개, 줄마다 40 + 60 */
const log = (scrolled: number) => new Box(scrolled, Array.from({ length: 20 }, () => new Box(0, [new Box(40), new Box(60)])))

describe('읽던 자리', () => {
  it('화면 맨 위의 줄을 고르고, 걸친 줄이면 그 안에서 고른다', () => {
    const inner = log(300)
    expect(placeShown(view, el(inner))).toEqual({ el: inner.children[3], at: 300 })
    // 줄의 앞 40px 이 아직 걸쳐 있으면 그것, 다 지나갔으면 다음 것
    const cut = log(320)
    expect(placeShown(view, el(cut))).toEqual({ el: cut.children[3]!.children[0], at: 300 })
    const past = log(350)
    expect(placeShown(view, el(past))).toEqual({ el: past.children[3]!.children[1], at: 340 })
  })
  it('빈 기록이면 없다', () => expect(placeShown(view, el(new Box(0)))).toBeNull())
  /** 기록을 담은 칸. 브라우저처럼 scrollTop 을 정수로 자른다 */
  const pane = (inner: Box) => ({ getBoundingClientRect: () => ({ top: 0, bottom: 500 }), get scrollTop() { return inner.h }, set scrollTop(v: number) { inner.h = Math.trunc(v) } }) as unknown as Element

  it('빠진 요소면 스크롤을 두고 지금 보이는 것을 고른다', () => {
    const inner = log(300)
    const was = placeShown(view, el(inner))!
    inner.children[3]!.up = null
    inner.children.splice(3, 1)
    expect(holdPlace(pane(inner), el(inner), was)).toEqual({ el: inner.children[3], at: 300 })
    expect(inner.h).toBe(300)
  })

  it('속성: 위가 얼마나 바뀌어도 보던 요소는 같은 높이에 있고, 다시 해도 움직이지 않는다', () => {
    for (let scrolled = 100; scrolled <= 1400; scrolled += 70)
      for (const d of [-40, -7, 0, 24, 976]) {
        const inner = log(scrolled)
        const was = placeShown(view, el(inner))!
        const y = was.el.getBoundingClientRect().top
        inner.children[0]!.children[0]!.h += d
        const held = holdPlace(pane(inner), el(inner), was)
        expect(was.el.getBoundingClientRect().top).toBe(y)
        const top = inner.h
        expect(holdPlace(pane(inner), el(inner), held)).toBe(held)
        expect(inner.h).toBe(top)
      }
  })

  it('속성: 소수로 몇 번을 바뀌어도 밀림이 쌓이지 않는다', () => {
    for (const d of [0.3, 7.3, -0.45, 24.5]) {
      const inner = log(900)
      let held = placeShown(view, el(inner))
      const y = held!.el.getBoundingClientRect().top
      for (let i = 0; i < 80; i++) {
        inner.children[0]!.children[1]!.h += d
        held = holdPlace(pane(inner), el(inner), held)
        expect(Math.abs(held!.el.getBoundingClientRect().top - y)).toBeLessThanOrEqual(1)
      }
    }
  })
})
