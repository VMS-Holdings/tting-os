// 화면이 기억하는 작은 값 (localStorage). 못 읽으면 처음 값이다.
import * as React from 'react'

const PREFIX = 'tting-task-manager.'

export function useStored<T>(key: string, initial: T): [T, (v: T) => void] {
  const [value, setValue] = React.useState<T>(() => {
    try {
      const raw = localStorage.getItem(PREFIX + key)
      return raw === null ? initial : (JSON.parse(raw) as T)
    } catch {
      return initial
    }
  })
  const set = React.useCallback(
    (v: T) => {
      setValue(v)
      try {
        localStorage.setItem(PREFIX + key, JSON.stringify(v))
      } catch {
        /* 저장 못 해도 이번 실행에는 기억한다 */
      }
    },
    [key],
  )
  return [value, set]
}
