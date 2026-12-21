import * as React from 'react'
import type { Message } from '../../api-types'
import { autoOf } from './blocks'
import { atBottom, holdPlace, type Place, placeShown, type Shape, shapeOf, stillFollows } from './follow'

/** 대화 기록의 스크롤을 맡는다. `vp` 는 스크롤되는 칸, `body` 는 그 안의 기록 (`[overflow-anchor:none]` 을 단다) */
export function useFollow(messages: Message[], session: string | null, highlightSeq?: number) {
  const vp = React.useRef<HTMLDivElement>(null)
  const body = React.useRef<HTMLDivElement>(null)
  /** 맨 아래를 보고 있다: 글이 늘면(승인 카드 · 일할 곳이 늦게 그려질 때도) 따라 내려간다 */
  const pinned = React.useRef(true)
  /** 위로 굴렸다: 아래로 내려오기 전에는 맨 아래 가까이여도 다시 붙지 않는다. 답이 오는 중에 천천히 굴려도 다음 글이 끌어내리지 않게 */
  const lifted = React.useRef(false)
  /** 위로 올려 읽는 자리: 위쪽 높이가 바뀌면 그만큼 스크롤을 옮긴다 */
  const reading = React.useRef<Place | null>(null)
  /** 여기서 맞춘 스크롤. 이 자리의 scroll 이벤트는 내가 움직인 것이 아니다 */
  const held = React.useRef(-1)
  const last = React.useRef<Shape>({ scrollTop: 0, scrollHeight: 0, clientHeight: 0 })
  const settle = React.useCallback(() => {
    const el = vp.current
    const inner = body.current
    if (!el || !inner) return
    if (pinned.current) el.scrollTop = el.scrollHeight
    else {
      reading.current = holdPlace(el, inner, reading.current)
      held.current = el.scrollTop
    }
    last.current = shapeOf(el)
  }, [])
  /** 내가 보낸 마지막 말. 새로 보내거나 다른 대화를 열면 맨 아래로 간다 */
  const mine = messages.findLast((m) => m.role === 'user' && !autoOf(m))?.seq
  const found = React.useRef<number | undefined>(undefined)
  React.useLayoutEffect(() => {
    const was = found.current
    found.current = highlightSeq
    lifted.current = false
    // 찾아온 자리를 읽다가 다른 칸을 골랐다: 그 자리에 둔다
    pinned.current = !highlightSeq && (!was || !vp.current || atBottom(shapeOf(vp.current)))
  }, [mine, session, highlightSeq])
  // 그린 것이 화면에 나오기 전에 맞춘다
  React.useLayoutEffect(settle)
  React.useEffect(() => {
    const el = vp.current
    const inner = body.current
    if (!el || !inner) return
    last.current = shapeOf(el)
    const onWheel = (e: WheelEvent) => {
      if (e.deltaY >= 0 || el.scrollTop <= 0) return
      lifted.current = true
      pinned.current = false
    }
    const onScroll = () => {
      const now = shapeOf(el)
      if (now.scrollTop > last.current.scrollTop) lifted.current = false
      pinned.current = !highlightSeq && !lifted.current && stillFollows(pinned.current, last.current, now)
      last.current = now
      if (pinned.current) reading.current = null
      else if (!reading.current || el.scrollTop !== held.current) reading.current = placeShown(el, inner)
    }
    const grow = new ResizeObserver(settle)
    grow.observe(inner)
    // 칸을 나누거나 경계를 끌어 높이가 줄 때도 맨 아래를 지킨다
    grow.observe(el)
    el.addEventListener('scroll', onScroll, { passive: true })
    el.addEventListener('wheel', onWheel, { passive: true })
    return () => {
      grow.disconnect()
      el.removeEventListener('scroll', onScroll)
      el.removeEventListener('wheel', onWheel)
    }
  }, [highlightSeq, settle])
  return { vp, body }
}
