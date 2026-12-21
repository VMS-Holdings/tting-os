// 대화 기록의 스크롤: 맨 아래를 보면 따라가고, 위로 올려 읽으면 보던 자리를 지킨다. WebKit 은 스크롤 앵커(overflow-anchor)를 하지 않는다

/** 맨 아래에서 이만큼 안이면 맨 아래를 보는 것이다 (px) */
const NEAR = 48

export type Shape = Pick<Element, 'scrollTop' | 'scrollHeight' | 'clientHeight'>

export const shapeOf = (el: Element): Shape => ({ scrollTop: el.scrollTop, scrollHeight: el.scrollHeight, clientHeight: el.clientHeight })

export const atBottom = (s: Shape) => s.scrollHeight - s.scrollTop - s.clientHeight < NEAR

/**
 * 스크롤이 움직인 뒤에도 맨 아래를 따라갈지.
 * 위로 올렸을 때만 푼다: 글이 늘어난 뒤에 늦게 온 scroll 이벤트나, 칸 크기가 바뀌며 브라우저가 옮긴 스크롤은 내가 올린 것이 아니다.
 */
export function stillFollows(following: boolean, was: Shape, now: Shape): boolean {
  if (atBottom(now)) return true
  return following && !(now.scrollTop < was.scrollTop && now.scrollHeight + now.clientHeight === was.scrollHeight + was.clientHeight)
}

/** 읽던 자리: 화면 맨 위에 걸린 요소와, 기록 안에서 그것이 있던 높이 */
export interface Place {
  el: Element
  at: number
}

const heightIn = (inner: Element, el: Element) => el.getBoundingClientRect().top - inner.getBoundingClientRect().top

export function placeShown(view: Element, inner: Element): Place | null {
  const top = view.getBoundingClientRect().top
  let el = inner
  for (;;) {
    const next = [...el.children].find((c) => c.getBoundingClientRect().bottom > top)
    if (!next) break
    el = next
    // 위가 잘리지 않은 요소면 충분하다. 잘렸으면(긴 답) 그 안에서 더 찾는다
    if (el.getBoundingClientRect().top >= top) break
  }
  return el === inner ? null : { el, at: heightIn(inner, el) }
}

/**
 * 위쪽 높이가 바뀌어 읽던 요소가 움직인 만큼 스크롤을 옮긴다. 그 요소가 빠졌으면 지금 보이는 것을 새로 고른다.
 * scrollTop 은 정수로 잘린다: 못 옮긴 소수는 자리에 남겨 다음에 함께 옮긴다. 버리면 바뀔 때마다 조금씩 밀린다.
 */
export function holdPlace(view: Element, inner: Element, was: Place | null): Place | null {
  if (!was || !inner.contains(was.el)) return placeShown(view, inner)
  const by = heightIn(inner, was.el) - was.at
  if (!by) return was
  const from = view.scrollTop
  view.scrollTop = from + by
  const left = by - (view.scrollTop - from)
  return { el: was.el, at: was.at + by - (Math.abs(left) < 1 ? left : 0) }
}
