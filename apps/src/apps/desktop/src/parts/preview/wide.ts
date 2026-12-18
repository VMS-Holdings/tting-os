// 결과물 「크게」: 방 목록과 할 일 칸을 접고 오른쪽 칸만 둔다 (대화 탭 할 일 방)
import * as React from 'react'

let wide = false
const subs = new Set<() => void>()

export function setWide(v: boolean): void {
  if (wide === v) return
  wide = v
  subs.forEach((f) => f())
}

export function useWide(): boolean {
  return React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => {
        subs.delete(f)
      }
    },
    () => wide,
  )
}
