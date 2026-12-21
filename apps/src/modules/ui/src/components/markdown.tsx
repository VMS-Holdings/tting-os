// 안전한 마크다운: 원시 HTML 은 버리거나 글자로 보이고, 링크는 셸이 연다.
import * as React from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { cn } from '../lib/cn'

export interface MarkdownProps {
  children: string
  className?: string
  /** 링크 클릭. 주지 않으면 http/https 만 새 창으로 */
  onLink?: (href: string) => void
  /** 이미지 주소 바꾸기 (Docs 의 상대 경로 그림) */
  resolveImage?: (src: string) => string | undefined
  /** 이미지 대신 그릴 부품 (Docs 의 마크 오버레이) */
  renderImage?: (src: string, alt: string) => React.ReactNode
  compact?: boolean
  /** `<태그>` 를 버리지 않고 글자로 보인다 (사람이 쓴 말) */
  htmlAsText?: boolean
  /** 문단 · 제목 · 목록 줄 · 표 · 코드에 원문 줄 `data-lines="L3-5"` 를 단다 (결과물 코멘트) */
  lines?: boolean
}

type Positioned = { position?: { start: { line: number }; end: { line: number } } } | undefined
const linesOf = (node: Positioned): { 'data-lines'?: string } => {
  const p = node?.position
  if (!p) return {}
  return { 'data-lines': p.start.line === p.end.line ? `L${p.start.line}` : `L${p.start.line}-${p.end.line}` }
}

const safeHref = (href: string | undefined) => (href && /^(https?:|mailto:|#|\.{0,2}\/|[\w-]+\/)/.test(href) ? href : undefined)

export function Markdown({ children, className, onLink, resolveImage, renderImage, compact, htmlAsText, lines }: MarkdownProps) {
  const at = (node: Positioned) => (lines ? linesOf(node) : {})
  // 부르는 쪽이 함수를 그릴 때마다 새로 만들어도 부품은 그대로다: 부품이 바뀌면 글 전체가 새로 그려져 스크롤이 튄다
  const link = React.useRef(onLink)
  link.current = onLink
  const components: Components = React.useMemo(
    () => ({
      a: ({ href, children: c }) => {
        const h = safeHref(href)
        return (
          <a
            href={h}
            onClick={(e) => {
              if (!h) return
              e.preventDefault()
              if (link.current) link.current(h)
              else if (/^https?:/.test(h)) window.open(h, '_blank', 'noopener')
            }}
            className="cursor-pointer text-ink underline decoration-accent underline-offset-4 hover:decoration-2"
          >
            {c}
          </a>
        )
      },
      img: ({ src, alt }) => {
        const s = typeof src === 'string' ? src : ''
        if (renderImage) return <>{renderImage(s, alt ?? '')}</>
        const r = resolveImage ? resolveImage(s) : /^https?:/.test(s) ? undefined : s
        return r ? <img src={r} alt={alt ?? ''} className="my-2 max-w-full rounded-lg border border-line" /> : null
      },
      code: ({ className: cls, children: c }) => {
        const block = /language-/.test(cls ?? '')
        return block ? (
          <code className="font-mono text-meta">{c}</code>
        ) : (
          <code className="rounded-[4px] bg-hover px-1 py-0.5 font-mono text-[0.9em]">{c}</code>
        )
      },
      pre: ({ node, children: c }) => (
        <pre {...at(node)} className="my-2 overflow-x-auto rounded-md border border-line bg-hover px-3 py-2 font-mono text-meta leading-relaxed">{c}</pre>
      ),
      table: ({ node, children: c }) => (
        <div {...at(node)} className="my-2 overflow-x-auto">
          <table className="w-full border-collapse text-sub">{c}</table>
        </div>
      ),
      th: ({ children: c }) => <th className="border-b border-line px-2 py-1.5 text-left text-meta font-semibold text-ink2">{c}</th>,
      td: ({ children: c }) => <td className="border-b border-line px-2 py-1.5 align-top">{c}</td>,
      blockquote: ({ node, children: c }) => <blockquote {...at(node)} className="my-2 border-l-2 border-accent pl-3 text-ink2">{c}</blockquote>,
      hr: () => <hr className="my-4 border-line" />,
      // 그림만 있는 문단은 div 로 (figure 가 p 안에 들어가지 않게)
      p: ({ node, children: c }) => {
        const kids = node?.children ?? []
        const onlyImg = kids.length > 0 && kids.every((k) => (k.type === 'element' && k.tagName === 'img') || (k.type === 'text' && !k.value.trim()))
        return onlyImg ? <div {...at(node)}>{c}</div> : <p {...at(node)}>{c}</p>
      },
      ...(lines
        ? {
            h1: ({ node, children: c }) => <h1 {...at(node)}>{c}</h1>,
            h2: ({ node, children: c }) => <h2 {...at(node)}>{c}</h2>,
            h3: ({ node, children: c }) => <h3 {...at(node)}>{c}</h3>,
            h4: ({ node, children: c }) => <h4 {...at(node)}>{c}</h4>,
            h5: ({ node, children: c }) => <h5 {...at(node)}>{c}</h5>,
            h6: ({ node, children: c }) => <h6 {...at(node)}>{c}</h6>,
            li: ({ node, children: c }) => <li {...at(node)}>{c}</li>,
          }
        : {}),
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [resolveImage, renderImage, lines],
  )
  return (
    <div
      className={cn(
        'min-w-0 text-ink [overflow-wrap:anywhere]',
        compact ? 'text-sub [&>*+*]:mt-1.5' : 'text-body [&>*+*]:mt-3',
        '[&_h1]:text-body [&_h1]:font-semibold [&_h2]:mt-5 [&>h2:first-child]:mt-0 [&_h2]:text-body [&_h2]:font-semibold [&_h3]:text-sub [&_h3]:font-semibold',
        '[&_ul]:list-disc [&_ul]:pl-5 [&_ol]:list-decimal [&_ol]:pl-5 [&_li+li]:mt-0.5 [&_li]:marker:text-ink2',
        '[&_strong]:font-semibold',
        className,
      )}
    >
      <ReactMarkdown remarkPlugins={[remarkGfm]} skipHtml={!htmlAsText} components={components}>
        {children}
      </ReactMarkdown>
    </div>
  )
}
