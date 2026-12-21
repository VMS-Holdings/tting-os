// 사이드바를 아이콘 줄로 접기. 고른 값은 이 컴퓨터에 기억한다.
import * as React from 'react'

const KEY = 'tting-task-manager.nav-rail'

const read = (): boolean => {
  try {
    return localStorage.getItem(KEY) === '1'
  } catch {
    return false
  }
}

let rail = typeof localStorage !== 'undefined' && read()
const subs = new Set<() => void>()

export function setRail(on: boolean): void {
  rail = on
  try {
    localStorage.setItem(KEY, on ? '1' : '0')
  } catch {
  }
  subs.forEach((f) => f())
}

export const useRail = (): boolean =>
  React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => {
        subs.delete(f)
      }
    },
    () => rail,
  )
