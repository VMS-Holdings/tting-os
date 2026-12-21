// @vitest-environment jsdom
import { Editor } from '@tiptap/core'
import { afterEach, describe, expect, it } from 'vitest'
import { ComposingEnter, markdownExtensions, markdownOf } from '../src/components/rich-input'

const made: Editor[] = []
const editor = (content = '') => {
  const e = new Editor({ element: document.createElement('div'), extensions: markdownExtensions(), content, contentType: 'markdown' })
  made.push(e)
  return e
}
const out = (e: Editor) => markdownOf(e.getMarkdown())
afterEach(() => made.splice(0).forEach((e) => e.destroy()))

describe('마크다운 입력칸', () => {
  it('친 글자는 바꾸지 않고 보낸다 (TipTap 은 <, &, _ 를 &lt; · \\_ 로 바꾼다)', () => {
    const e = editor()
    const typed = 'rename <Button> & fix snake_case in a*b, C:\\path [x] ~y~ `z'
    e.view.dispatch(e.state.tr.insertText(typed))
    expect(out(e)).toBe(typed)
  })
  it('붙여넣은 글의 URL · 태그는 글자로 읽는다', () => {
    for (const md of ['see http://x.com/a_b ok', '<http://x.com>', 'a <b> & c', '<div>hi</div>', 'x < y && z > w']) expect(out(editor(md))).toBe(md)
  })
  it('제목 · 목록 · 굵게 · 코드는 서식으로 읽고 그대로 돌려준다', () => {
    const md = '# 제목\n\n## 둘째\n\n- a\n- b\n\n1. x\n2. y\n\n**굵게** `<b>` ~~취소~~ [링크](http://x)\n\n> 인용\n\n```ts\nconst a = 1\n```'
    const e = editor(md)
    expect(e.getJSON().content?.map((n) => n.type)).toEqual(['heading', 'heading', 'bulletList', 'orderedList', 'paragraph', 'blockquote', 'codeBlock'])
    expect(out(e)).toBe(md)
  })
  it('노트의 체크 목록 · 그림 · 표 · 겹친 목록 · 페이지 링크가 빠지지 않는다', () => {
    const md = [
      '**To do**\n\n- [ ] Send the Q1 quote\n- [x] Book the room\n  - [ ] child',
      '## Signups\n\n![Signups per month](img-signups.png)\n\n> from the dashboard',
      'text ![inline](a.png) more',
      '- a\n  - nested\n    - deeper\n- b',
      '- [Q1 plan](./q1-plan/page.md)',
    ]
    for (const m of md) expect(out(editor(m))).toBe(m)
    const table = out(editor('| Region | Rate |\n| --- | --- |\n| KR | 3% |'))
    expect(table.split('\n').map((l) => l.replace(/ +/g, ' '))).toEqual(['| Region | Rate |', '| ------ | ---- |', '| KR | 3% |'])
  })
  it('한 문단 안의 줄바꿈은 줄바꿈으로 남는다 (예전에 쓴 글)', () => {
    expect(out(editor('첫 줄\n둘째 줄'))).toBe('첫 줄\n둘째 줄')
  })
  it('입력기가 조합 중인 Enter 는 글을 바꾸지 않는다 (조합 이벤트 없이 와도)', () => {
    const e = new Editor({ element: document.createElement('div'), extensions: [...markdownExtensions(), ComposingEnter], content: '첫 줄', contentType: 'markdown' })
    made.push(e)
    e.commands.focus('end')
    const enter = (isComposing: boolean) => {
      const ev = new KeyboardEvent('keydown', { key: 'Enter', isComposing, bubbles: true, cancelable: true })
      e.view.dom.dispatchEvent(ev)
      return ev.defaultPrevented
    }
    expect(enter(true)).toBe(true)
    expect(e.getJSON().content).toHaveLength(1)
    enter(false)
    expect(e.getJSON().content).toHaveLength(2)
  })
})
