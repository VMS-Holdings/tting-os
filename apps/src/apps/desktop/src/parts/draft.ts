// 보내지 않은 글. 방 · Run 을 옮겨 다녀 칸이 다시 그려져도 앱이 켜져 있는 동안 남는다.
import * as React from 'react'

const drafts = new Map<string, string>()

/** 아직 열지 않은 방의 입력을 채워 둔다. 그 방을 열기 전에 부른다 */
export const fillDraft = (key: string, text: string): void => void drafts.set(key, text)

export function useDraft(key: string): [string, (text: string) => void] {
  const [[text = ''], put] = useDrafts([key])
  return [text, React.useCallback((next: string) => put(key, next), [put, key])]
}

/** 여러 칸의 글을 한곳에서 읽고 쓴다 */
export function useDrafts(keys: readonly string[]): [string[], (key: string, text: string) => void] {
  const [, redraw] = React.useReducer((n: number) => n + 1, 0)
  const put = React.useCallback((key: string, text: string) => {
    if (text) drafts.set(key, text)
    else drafts.delete(key)
    redraw()
  }, [])
  return [keys.map((k) => drafts.get(k) ?? ''), put]
}
