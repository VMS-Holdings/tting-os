// 인용 글 강조: DOM 을 바꾸지 않고 CSS Custom Highlight(`::highlight(name)`)로 칠한다.
// 글이 여러 글자 마디(마크다운 굵은 글 · pdf.js 글자 층)에 걸쳐도 찾는다.

/** 이 이름들만 theme.css 에 색이 있다 */
export type QuoteTone = 'preview-quote' | 'preview-draft' | 'preview-done'

const squash = (s: string) => s.replace(/\s+/g, ' ')

/** root 안 글에서 quote 가 처음 나오는 자리 (공백은 하나로 본다) */
export function findQuote(root: Node, quote: string): Range | null {
  const doc = root.ownerDocument ?? (root as Document)
  const want = squash(quote).trim()
  if (!want) return null
  const nodes: { node: Text; from: number }[] = []
  let all = ''
  const walk = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT)
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const t = n as Text
    nodes.push({ node: t, from: all.length })
    all += t.data
  }
  // 공백을 접은 글에서 찾고, 원래 글의 자리로 되돌린다
  const map: number[] = []
  let flat = ''
  for (let i = 0; i < all.length; i++) {
    const ws = /\s/.test(all[i]!)
    if (ws && flat.endsWith(' ')) continue
    map.push(i)
    flat += ws ? ' ' : all[i]
  }
  const at = flat.indexOf(want)
  if (at < 0) return null
  const start = map[at]!
  const end = map[at + want.length - 1]! + 1
  const locate = (pos: number, edge: 'start' | 'end') => {
    for (let i = nodes.length - 1; i >= 0; i--) {
      const { node, from } = nodes[i]!
      if (edge === 'start' ? pos >= from : pos > from) return { node, offset: pos - from }
    }
    return null
  }
  const a = locate(start, 'start')
  const b = locate(end, 'end')
  if (!a || !b) return null
  const r = doc.createRange()
  r.setStart(a.node, Math.min(a.offset, a.node.length))
  r.setEnd(b.node, Math.min(b.offset, b.node.length))
  return r
}

type HighlightCtor = new (...ranges: Range[]) => unknown
type Registry = { set: (name: string, h: unknown) => void; delete: (name: string) => void }

/** 창(window · iframe 창)마다 이름별로 칠한다. 지원하지 않는 웹뷰는 아무 일도 하지 않는다 */
export function paintQuotes(win: Window, root: Node, groups: { tone: QuoteTone; quotes: string[] }[]): () => void {
  const css = (win as unknown as { CSS?: { highlights?: Registry } }).CSS
  const Ctor = (win as unknown as { Highlight?: HighlightCtor }).Highlight
  if (!css?.highlights || !Ctor) return () => undefined
  const reg = css.highlights
  for (const g of groups) {
    const ranges = g.quotes.map((q) => findQuote(root, q)).filter((r): r is Range => !!r)
    if (ranges.length) reg.set(g.tone, new Ctor(...ranges))
    else reg.delete(g.tone)
  }
  return () => {
    for (const g of groups) reg.delete(g.tone)
  }
}

/** 강조 색 (iframe 안에 넣는 글). 색은 토큰 변수. 결과물 페이지의 글자가 비치게 모두 반투명이다 */
export const QUOTE_CSS = `::highlight(preview-quote){background-color:color-mix(in srgb,var(--accent) 24%,transparent)}
::highlight(preview-draft){background-color:color-mix(in srgb,var(--warn) 30%,transparent)}
::highlight(preview-done){background-color:color-mix(in srgb,var(--ok) 20%,transparent)}`
