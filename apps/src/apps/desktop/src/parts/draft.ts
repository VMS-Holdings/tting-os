// 보내지 않은 글. 방 · Run 을 옮겨 다녀 칸이 다시 그려져도 앱이 켜져 있는 동안 남는다.
import * as React from 'react'

const drafts = new Map<string, string>()

export function useDraft(key: string): [string, (text: string) => void] {
  const [, redraw] = React.useReducer((n: number) => n + 1, 0)
  const set = React.useCallback(
    (text: string) => {
      if (text) drafts.set(key, text)
      else drafts.delete(key)
      redraw()
    },
    [key],
  )
  return [drafts.get(key) ?? '', set]
}
