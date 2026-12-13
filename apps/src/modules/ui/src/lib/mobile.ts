// 모바일 부품 공용 훅: 키보드 높이 · 겹창을 띄울 곳 · 제어/비제어 값 · 포인터 끌기.
import * as React from 'react'
import { keyboardInset, type Sample, velocityOf } from './gesture'

interface ViewportLike extends EventTarget {
  height: number
  offsetTop: number
}

export interface KeyboardHost {
  innerHeight: number
  visualViewport?: ViewportLike | null
}

/** 키보드 높이가 바뀔 때마다 cb. 처음 값도 한 번 준다. 돌려준 함수로 끊는다 */
export function subscribeKeyboardInset(host: KeyboardHost, cb: (inset: number) => void): () => void {
  const vv = host.visualViewport
  if (!vv) {
    cb(0)
    return () => undefined
  }
  let last = -1
  const read = () => {
    const next = keyboardInset(host.innerHeight, vv.height, vv.offsetTop)
    if (next !== last) {
      last = next
      cb(next)
    }
  }
  read()
  vv.addEventListener('resize', read)
  vv.addEventListener('scroll', read)
  return () => {
    vv.removeEventListener('resize', read)
    vv.removeEventListener('scroll', read)
  }
}

/** 화면 키보드가 가린 높이 (px). override 를 주면 그 값 (갤러리 · 시험용) */
export function useKeyboardInset(override?: number): number {
  const [inset, setInset] = React.useState(0)
  React.useEffect(() => {
    if (override !== undefined || typeof window === 'undefined') return
    return subscribeKeyboardInset(window, setInset)
  }, [override])
  return override ?? inset
}

const PortalContainerContext = React.createContext<HTMLElement | null>(null)

/** 바텀 시트 · 액션 시트 · 모바일 토스트가 뜰 곳 (기본은 body). 갤러리의 폰 틀처럼 화면 일부를 폰으로 쓸 때 준다 */
export const PortalContainer = PortalContainerContext.Provider

export function usePortalContainer(): HTMLElement | null {
  return React.useContext(PortalContainerContext)
}

/** value 가 있으면 제어, 없으면 안에서 들고 있는 값 */
export function useControllable<T>(value: T | undefined, fallback: T, onChange?: (v: T) => void): [T, (v: T) => void] {
  const [inner, setInner] = React.useState(fallback)
  const controlled = value !== undefined
  const set = React.useCallback(
    (v: T) => {
      if (!controlled) setInner(v)
      onChange?.(v)
    },
    [controlled, onChange],
  )
  return [controlled ? value : inner, set]
}

export interface DragState {
  dx: number
  dy: number
  /** 이번 끌기의 처음 움직인 방향 */
  axis: 'x' | 'y' | null
  vx: number
  vy: number
}

/** 포인터(손가락 · 마우스 · 펜) 끌기. start 가 false 를 돌려주면 이번 누름은 끌지 않는다 */
export function usePointerDrag(h: {
  start?: (e: React.PointerEvent) => boolean | void
  move: (s: DragState, e: PointerEvent) => void
  end: (s: DragState, cancelled: boolean) => void
}) {
  const ref = React.useRef(h)
  ref.current = h
  return React.useCallback((e: React.PointerEvent) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return
    if (ref.current.start?.(e) === false) return
    // 창에서 듣는다: 마우스가 요소 밖으로 나가도 이어지고, 안쪽 버튼 클릭을 빼앗지 않는다 (손가락은 원래 붙잡혀 있다)
    const id = e.pointerId
    const x0 = e.clientX
    const y0 = e.clientY
    const xs: Sample[] = [{ t: e.timeStamp, v: x0 }]
    const ys: Sample[] = [{ t: e.timeStamp, v: y0 }]
    const s: DragState = { dx: 0, dy: 0, axis: null, vx: 0, vy: 0 }
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== id) return
      s.dx = ev.clientX - x0
      s.dy = ev.clientY - y0
      xs.push({ t: ev.timeStamp, v: ev.clientX })
      ys.push({ t: ev.timeStamp, v: ev.clientY })
      if (xs.length > 12) {
        xs.shift()
        ys.shift()
      }
      ref.current.move(s, ev)
    }
    const finish = (cancelled: boolean) => (ev: PointerEvent) => {
      if (ev.pointerId !== id) return
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', cancel)
      s.vx = velocityOf(xs)
      s.vy = velocityOf(ys)
      ref.current.end(s, cancelled)
    }
    const up = finish(false)
    const cancel = finish(true)
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', cancel)
  }, [])
}
