// 그려 놓은 마크다운에서 누른 자리를 편집기의 같은 글자로 옮긴다. 글은 같아도 줄 간격이 달라 화면 좌표로는 맞지 않는다.
import type { Node } from '@tiptap/pm/model'

/** 공백을 뺀 글자 `after` 개 뒤. `next` 면 그 다음 글자의 앞(줄 · 낱말의 처음)이다 */
export interface Caret {
  after: number
  next: boolean
}

const letters = (s: string) => s.replace(/\s/g, '').length

/** 화면의 (x, y) 가 `root` 안의 어느 글자인가. 글자 위가 아니면 null */
export function caretAt(root: HTMLElement, x: number, y: number): Caret | null {
  const range = root.ownerDocument.caretRangeFromPoint?.(x, y)
  const at = range?.startContainer
  if (!range || !at || at.nodeType !== at.TEXT_NODE || !root.contains(at)) return null
  const before = root.ownerDocument.createRange()
  before.setStart(root, 0)
  before.setEnd(at, range.startOffset)
  const last = at.nodeValue?.[range.startOffset - 1]
  return { after: letters(before.toString()), next: !last || !last.trim() }
}

/** 편집기 문서에서 그 자리. 글자가 모자라면 맨 끝 */
export function caretPos(doc: Node, { after, next }: Caret): number {
  let left = next ? after + 1 : after
  if (left <= 0) return 1
  let found: number | null = null
  doc.descendants((node, pos) => {
    if (found !== null) return false
    const text = node.isText ? node.text! : ''
    for (let i = 0; i < text.length && found === null; i++) if (text[i]!.trim() && --left === 0) found = pos + i + (next ? 0 : 1)
    return found === null
  })
  return found ?? doc.content.size
}
