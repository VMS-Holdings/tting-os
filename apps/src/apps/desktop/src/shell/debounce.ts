// 마지막 호출만 ms 뒤에 부른다. flush 는 기다리던 것을 바로, cancel 은 버린다.
import * as React from 'react'

interface Debounced<A extends unknown[]> {
  (...args: A): void
  flush(): void
  cancel(): void
  pending(): boolean
}

export function debounce<A extends unknown[]>(fn: (...args: A) => void, ms: number): Debounced<A> {
  let timer: ReturnType<typeof setTimeout> | null = null
  let last: A | null = null
  const run = () => {
    timer = null
    const a = last
    last = null
    if (a) fn(...a)
  }
  const d = ((...args: A) => {
    last = args
    if (timer) clearTimeout(timer)
    timer = setTimeout(run, ms)
  }) as Debounced<A>
  d.flush = () => {
    if (timer) clearTimeout(timer)
    run()
  }
  d.cancel = () => {
    if (timer) clearTimeout(timer)
    timer = null
    last = null
  }
  d.pending = () => timer !== null
  return d
}

/** 값이 ms 동안 그대로일 때만 따라가는 값 (입력을 멈추면 부르는 검색) */
export function useDebounced<T>(value: T, ms: number): T {
  const [settled, setSettled] = React.useState(value)
  const push = React.useMemo(() => debounce(setSettled, ms), [ms])
  React.useEffect(() => push(value), [push, value])
  React.useEffect(() => () => push.cancel(), [push])
  return settled
}
