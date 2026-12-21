// @vitest-environment jsdom
import { Editor } from '@tiptap/core'
import { afterEach, describe, expect, it } from 'vitest'
import { markdownExtensions } from '../src/components/rich-input'
import { caretPos } from '../src/lib/caret'

const made: Editor[] = []
const editor = (content: string) => {
  const e = new Editor({ element: document.createElement('div'), extensions: markdownExtensions(), content, contentType: 'markdown' })
  made.push(e)
  return e
}
afterEach(() => made.splice(0).forEach((e) => e.destroy()))

const MD = '# 제목 하나\n\n첫 문단은 **굵은** 글과 [링크](https://example.com)\n둘째 줄\n\n- 항목 a\n- 항목 b\n\n1. one\n2. two\n\n```\ncode  here\n```\n\n끝.'
const dense = (s: string) => s.replace(/\s/g, '')

describe('읽던 글에서 누른 자리로 커서를 옮긴다', () => {
  it('어느 글자든 그 글자의 앞과 뒤를 찾는다', () => {
    const { doc } = editor(MD).state
    const all = dense(doc.textContent)
    for (let n = 0; n < all.length; n++) {
      const before = caretPos(doc, { after: n, next: true })
      expect(doc.textBetween(before, before + 1)).toBe(all[n])
      const after = caretPos(doc, { after: n + 1, next: false })
      expect(after).toBe(before + 1)
      // 옮긴 자리 앞의 글자 수는 누른 자리 앞의 글자 수와 같다
      expect(dense(doc.textBetween(0, before)).length).toBe(n)
    }
  })

  it('줄 끝을 누르면 그 줄에, 줄 처음을 누르면 다음 줄에 남는다', () => {
    const { doc } = editor('ab\n\ncd').state
    expect(doc.resolve(caretPos(doc, { after: 2, next: false })).parent.textContent).toBe('ab')
    expect(doc.resolve(caretPos(doc, { after: 2, next: true })).parent.textContent).toBe('cd')
  })

  it('글자가 모자라면 맨 끝, 빈 글이면 첫 자리', () => {
    const { doc } = editor('ab').state
    expect(caretPos(doc, { after: 9, next: false })).toBe(doc.content.size)
    expect(caretPos(doc, { after: 0, next: false })).toBe(1)
  })
})
