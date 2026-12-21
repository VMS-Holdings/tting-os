// 떠 있는 새 할 일 입력의 규칙: 제목과 본문 짓기.
const TITLE_MAX = 120

const FENCE_OR_RULE = /^(?:```|~~~).*$|^(?:-{3,}|\*{3,}|_{3,})$/
const LINE_MARK = /^(?:#{1,6}\s+|>\s*|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)/
const INLINE_MARK = /\*\*|__|~~|`/g

const plainLine = (line: string) => line.trim().replace(FENCE_OR_RULE, '').replace(LINE_MARK, '').replace(INLINE_MARK, '').trim()

/** 제목은 첫 줄이다 */
export const titleOf = (text: string): string => (text.split('\n').map(plainLine).find(Boolean) ?? '').slice(0, TITLE_MAX)

/** 할 일 본문. 제목 한 줄뿐이면 없다 */
export function bodyOf(text: string): string | undefined {
  const body = text.trim()
  const lines = body.split('\n').filter((l) => l.trim())
  if (!lines.length || (lines.length === 1 && plainLine(lines[0]!) === titleOf(body))) return undefined
  return body
}
