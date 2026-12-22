// 결과물 · 코멘트 계산 (화면 없이 시험한다)
import type { Preview, PreviewComment, PreviewKind } from '../../api-types'

export type CommentState = 'draft' | 'sent' | 'addressed' | 'declined'

/** 코멘트를 다는 자리 (보내기 전 고른 것) */
export interface Pick {
  anchor?: string
  quote?: string
  page?: number
  rect?: [number, number, number, number]
  mark?: 'pin' | 'rect' | 'text'
}

export function stateOf(c: PreviewComment, addressed?: ReadonlySet<number>): CommentState {
  if (c.answer_state === 'declined') return 'declined'
  if (c.answer_state === 'addressed' || c.addressed || addressed?.has(c.n)) return 'addressed'
  return c.sent_at ? 'sent' : 'draft'
}

export const unsentOf = (list: readonly PreviewComment[]) => list.filter((c) => !c.sent_at)

/** 미리 보기를 그리는 종류 */
export const viewable = (k: PreviewKind) => k !== 'other'

/** 보낼 곳: 결과물을 만든 Run, 없으면 할 일 대화 */
export const makerOf = (p: Preview | undefined): 'chat' | `run:${string}` => (p?.run_id ? `run:${p.run_id}` : 'chat')

/** 「만든 곳으로 나눠서」 보낼 때 곳마다 몇 개 */
export function splitByMaker(comments: readonly PreviewComment[], previews: readonly Preview[]): Map<string, number> {
  const out = new Map<string, number>()
  for (const c of comments) {
    const p = previews.find((x) => x.id === c.preview_id)
    const k = p ? makerOf(p) : c.run_id ? `run:${c.run_id}` : 'chat'
    out.set(k, (out.get(k) ?? 0) + 1)
  }
  return out
}

/** 결과물 탭 순서: 만든 때 순 */
export const ordered = (list: readonly Preview[]) => [...list].sort((a, b) => a.created_at.localeCompare(b.created_at))

/** 코멘트를 결과물 이름으로 묶을 때의 열쇠 */
export const previewOf = (c: PreviewComment, list: readonly Preview[]) => list.find((p) => p.id === c.preview_id)

/** 요소의 자리 (data-anchor 가 없는 HTML): `body > main:nth-of-type(1) > …` */
export function cssPath(el: Element): string {
  const parts: string[] = []
  for (let e: Element | null = el; e && e.tagName !== 'BODY' && e.tagName !== 'HTML'; e = e.parentElement) {
    const tag = e.tagName.toLowerCase()
    const same = e.parentElement ? [...e.parentElement.children].filter((x) => x.tagName === e!.tagName) : []
    parts.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(e) + 1})` : tag)
  }
  return ['body', ...parts].join(' > ')
}

/** `css:` 로 시작하면 요소 경로, 아니면 data-anchor 값 */
export const anchorSelector = (anchor: string) => (anchor.startsWith('css:') ? anchor.slice(4) : `[data-anchor="${CSS.escape(anchor)}"]`)

// 고른 글은 표의 칸 · 줄 사이에 공백이 끼고 원문에는 없다: 인용이 아직 있는지는 공백을 빼고 견준다
const dense = (s: string) => s.replace(/\s+/g, '')

/** 마크다운 원문에서 꾸밈 글자와 공백을 뺀 글 (인용이 아직 있는지 볼 때) */
export const plainOf = (md: string) => dense(md.replace(/[*_`#>~|\\[\]]/g, ''))

/** HTML 의 보이는 글에서 공백을 뺀 것 */
export function textOfHtml(html: string): string {
  const d = new DOMParser().parseFromString(html, 'text/html')
  return dense(d.body?.textContent ?? '')
}

/** 인용이 지금 결과물에 없다 (고쳐져서). text 는 plainOf · textOfHtml 의 글 */
export function quoteGone(c: PreviewComment, text: string | null): boolean {
  if (!c.quote || text === null) return false
  return !text.includes(dense(c.quote))
}

/** 파일 크기 */
export function sizeLabel(n: number | null): string {
  if (n === null) return ''
  if (n < 1024) return `${n} B`
  if (n < 1024 ** 2) return `${Math.round(n / 1024)} KB`
  return `${(n / 1024 ** 2).toFixed(1)} MB`
}

/** data: 주소 → 바이트 */
export async function bytesOf(url: string): Promise<Uint8Array> {
  return new Uint8Array(await (await fetch(url)).arrayBuffer())
}
