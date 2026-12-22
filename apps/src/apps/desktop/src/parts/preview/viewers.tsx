// 결과물 종류마다의 보기: 문서(마크다운) · HTML(스크립트 끈 iframe) · PDF(쪽 + 글자 층) · 그림(점 · 영역 · 글 넣기)
import {
  Button,
  CodeView,
  EmptyState,
  ErrorLine,
  Markdown,
  MarkSurface,
  type MarkTone,
  MarkLayer,
  paintQuotes,
  PdfPages,
  QUOTE_CSS,
  type QuoteTone,
  Segmented,
  SkeletonList,
  type SurfaceMark,
} from '@tting-task-manager/ui'
import { FileQuestion, MapPin, SquareDashed, Type } from 'lucide-react'
import * as React from 'react'
import { openPreview } from '../../api'
import type { Preview, PreviewComment } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { anchorSelector, bytesOf, type CommentState, cssPath, type Pick, plainOf, stateOf, textOfHtml } from './outputs'
import { BAR_STRIP, BARE_RULES, BARE_VARS, barRoom, followTheme, isBare, rollBy } from './page'

export interface ViewerProps {
  preview: Preview
  comments: PreviewComment[]
  pick: Pick | null
  onPick: (p: Pick) => void
  /** 그림에 바로 넣은 글 */
  onAddText: (at: [number, number], body: string) => Promise<boolean>
  /** 반짝일 코멘트 (코멘트 칸에서 눌렀을 때) */
  focus: { n: number; at: number } | null
  /** 인용이 아직 있는지 볼 글 (문서 · HTML) */
  onText: (text: string | null) => void
  active: boolean
}

const toneOf = (s: CommentState): MarkTone => s

function quoteGroups(comments: PreviewComment[], addressed: ReadonlySet<number>, pick: Pick | null): { tone: QuoteTone; quotes: string[] }[] {
  const done = (c: PreviewComment) => ['addressed', 'declined'].includes(stateOf(c, addressed))
  const q = (list: PreviewComment[]) => list.filter((c) => c.quote).map((c) => c.quote!)
  return [
    { tone: 'preview-quote', quotes: q(comments.filter((c) => !done(c))) },
    { tone: 'preview-done', quotes: q(comments.filter(done)) },
    { tone: 'preview-draft', quotes: pick?.quote ? [pick.quote] : [] },
  ]
}

/** root 안 글이 바뀔 때마다(쪽 · 글자 층이 늦게 그려질 때도) 인용을 다시 칠한다 */
function useQuotePaint(win: Window | null | undefined, root: Node | null | undefined, groups: { tone: QuoteTone; quotes: string[] }[]) {
  const key = JSON.stringify(groups)
  React.useEffect(() => {
    if (!win || !root) return
    let undo = paintQuotes(win, root, groups)
    let timer = 0
    // 타이머는 셸 창 것: 스크립트 꺼진 iframe 창의 타이머는 WebKit 이 돌리지 않는다
    const mo = new MutationObserver(() => {
      window.clearTimeout(timer)
      timer = window.setTimeout(() => {
        undo()
        undo = paintQuotes(win, root, groups)
      }, 80)
    })
    mo.observe(root, { childList: true, subtree: true, characterData: true })
    return () => {
      mo.disconnect()
      window.clearTimeout(timer)
      undo()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [win, root, key])
}

/** 고른 글 (2자 넘게, root 안에서) */
function selectedQuote(win: Window, root: Node): { quote: string; node: Element | null } | null {
  const s = win.getSelection()
  const q = s?.toString().replace(/\s+/g, ' ').trim()
  if (!s || !q || q.length < 2 || !root.contains(s.anchorNode)) return null
  const n = s.anchorNode
  const node = n?.nodeType === Node.ELEMENT_NODE ? (n as Element) : (n?.parentElement ?? null)
  s.removeAllRanges()
  return { quote: q.slice(0, 200), node }
}

function flashEl(el: Element | null | undefined) {
  if (!el) return
  el.scrollIntoView({ block: 'center', behavior: 'smooth' })
  el.setAttribute('data-flash', '')
  window.setTimeout(() => el.removeAttribute('data-flash'), 1200)
}

export function Viewer(p: ViewerProps) {
  const t = useT()
  if (!p.preview.exists)
    return <EmptyState className="h-full" icon={<FileQuestion />} title={t('chat.output_missing')} description={p.preview.path} />
  switch (p.preview.kind) {
    case 'doc':
      return <DocViewer {...p} />
    case 'code':
      return <CodeViewer {...p} />
    case 'html':
      return <HtmlViewer {...p} />
    case 'pdf':
      return <PdfViewer {...p} />
    case 'image':
      return <ImageViewer {...p} />
    default:
      return (
        <EmptyState
          className="h-full"
          icon={<FileQuestion />}
          title={p.preview.name}
          description={t('chat.output_other')}
          action={<Button onClick={() => void openPreview(p.preview.id)}>{t('chat.output_open')}</Button>}
        />
      )
  }
}

function useContent(id: string, active: boolean) {
  return useLatest('preview.get', { id }, { active, scopes: ['previews'] })
}

function Loading({ error, reload }: { error: string | null; reload: () => void }) {
  const t = useT()
  return error ? (
    <ErrorLine className="p-4" onRetry={reload} retryLabel={t('common.retry')}>
      {error}
    </ErrorLine>
  ) : (
    <SkeletonList className="p-4" rows={6} />
  )
}

function DocViewer({ preview, comments, pick, onPick, focus, onText, active }: ViewerProps) {
  const got = useContent(preview.id, active)
  const box = React.useRef<HTMLDivElement>(null)
  const [root, setRoot] = React.useState<HTMLDivElement | null>(null)
  const text = got.data?.text ?? null
  React.useEffect(() => onText(text === null ? null : plainOf(text)), [text, onText])
  useQuotePaint(window, root, quoteGroups(comments, new Set(), pick))
  // 줄을 단 코멘트 · 고른 줄 표시
  React.useEffect(() => {
    const r = box.current
    if (!r) return
    r.querySelectorAll('[data-cm],[data-pick]').forEach((e) => (e.removeAttribute('data-cm'), e.removeAttribute('data-pick')))
    for (const c of comments) if (c.anchor && !c.quote) r.querySelector(`[data-lines="${CSS.escape(c.anchor)}"]`)?.setAttribute('data-cm', `c${c.n}`)
    if (pick?.anchor && !pick.quote) r.querySelector(`[data-lines="${CSS.escape(pick.anchor)}"]`)?.setAttribute('data-pick', '')
  }, [comments, pick, text])
  React.useEffect(() => {
    if (!focus || !box.current) return
    const c = comments.find((x) => x.n === focus.n)
    const r = box.current
    flashEl(c?.anchor ? r.querySelector(`[data-lines="${CSS.escape(c.anchor)}"]`) : r.querySelector('[data-cm]'))
  }, [focus, comments])
  if (text === null) return <Loading error={got.error} reload={got.reload} />
  const up = (e: React.MouseEvent) => {
    const r = box.current
    if (!r) return
    const q = selectedQuote(window, r)
    const block = (q?.node ?? (e.target as Element)).closest?.('[data-lines]')
    const lines = block?.getAttribute('data-lines') ?? undefined
    if (q) onPick({ quote: q.quote, anchor: lines })
    else if (lines) onPick({ anchor: lines })
  }
  return (
    <div className="h-full overflow-auto bg-muted p-3">
      <div
        ref={(el) => {
          box.current = el
          setRoot(el)
        }}
        data-testid="output-doc"
        onMouseUp={up}
        className="mx-auto max-w-page rounded-lg border border-line bg-panel px-8 py-6 [&_[data-cm]]:rounded-sm [&_[data-cm]]:bg-accent-soft [&_[data-flash]]:outline-2 [&_[data-flash]]:outline-accent [&_[data-lines]]:cursor-pointer [&_[data-lines]:hover]:bg-hover [&_[data-pick]]:rounded-sm [&_[data-pick]]:bg-warn-soft"
      >
        <Markdown lines className="[&_h1]:text-title [&_h2]:text-heading [&_h3]:text-body">
          {text}
        </Markdown>
      </div>
    </div>
  )
}

/** 코드: 줄을 누르거나 글을 끌어 코멘트를 단다 */
function CodeViewer({ preview, comments, pick, onPick, focus, onText, active }: ViewerProps) {
  const got = useContent(preview.id, active)
  const box = React.useRef<HTMLDivElement>(null)
  const [root, setRoot] = React.useState<HTMLDivElement | null>(null)
  const text = got.data?.text ?? null
  React.useEffect(() => onText(text === null ? null : plainOf(text)), [text, onText])
  useQuotePaint(window, root, quoteGroups(comments, new Set(), pick))
  const marked = React.useMemo(() => {
    const m = new Map<number, 'pick' | 'comment'>()
    const line = (a: string | null | undefined) => Number(/^L(\d+)/.exec(a ?? '')?.[1] ?? 0)
    for (const c of comments) if (!c.quote && line(c.anchor)) m.set(line(c.anchor), 'comment')
    if (!pick?.quote && line(pick?.anchor)) m.set(line(pick?.anchor), 'pick')
    return m
  }, [comments, pick])
  React.useEffect(() => {
    const c = focus && comments.find((x) => x.n === focus.n)
    const n = /^L(\d+)/.exec(c?.anchor ?? '')?.[1]
    if (n) flashEl(box.current?.querySelector(`[data-line="${n}"]`))
  }, [focus, comments])
  if (text === null) return <Loading error={got.error} reload={got.reload} />
  const up = (e: React.MouseEvent) => {
    const r = box.current
    if (!r) return
    const q = selectedQuote(window, r)
    const n = (q?.node ?? (e.target as Element)).closest?.('[data-line]')?.getAttribute('data-line')
    if (q) onPick({ quote: q.quote, anchor: n ? `L${n}` : undefined })
    else if (n) onPick({ anchor: `L${n}` })
  }
  return (
    <div
      ref={(el) => {
        box.current = el
        setRoot(el)
      }}
      onMouseUp={up}
      className="h-full overflow-auto bg-muted p-3 [&_[data-line]]:cursor-pointer [&_[data-line]:hover]:bg-hover"
      data-testid="output-code"
    >
      <CodeView text={text} marked={marked} />
    </div>
  )
}

/**
 * iframe 안에 넣는 표시 규칙. 색은 frameCss 가 --tting-task-manager-* 로 바꿔 넣는다.
 * 스크롤 막대 자리는 판이 덮지 않아 거기서 굴린 휠은 문서가 직접 받는다. 끝에 닿아도 판 위에서 굴릴 때처럼 더 밀리지 않게 한다.
 */
const FRAME_RULES = `${QUOTE_CSS}
:root{overscroll-behavior:none}
[data-tting-task-manager-hover]{outline:2px solid var(--accent);outline-offset:2px}
[data-tting-task-manager-pick]{outline:2px solid var(--warn)!important;outline-offset:2px}
[data-tting-task-manager-cm]{outline:2px solid var(--accent);outline-offset:2px;position:relative}
[data-tting-task-manager-cm]::after{content:attr(data-tting-task-manager-cm);position:absolute;top:-10px;right:-10px;min-width:18px;padding:0 5px;border-radius:9px;background:var(--accent);color:var(--on-accent);font:600 11px/18px ui-monospace,monospace;text-align:center;z-index:2}
[data-tting-task-manager-done]{outline-color:var(--ok)}
[data-tting-task-manager-done]::after{background:var(--ok)}
[data-addressed]{outline:2px dashed var(--ok);outline-offset:3px}
[data-flash]{outline:3px solid var(--accent)!important;outline-offset:3px}`

const FRAME_VARS = ['accent', 'on-accent', 'warn', 'ok']

// 셸 토큰을 그대로 넣으면 결과물 페이지의 같은 이름 변수(--accent 등)를 덮는다: 이름 앞에 tting-task-manager 를 붙여 값만 넘긴다
function frameCss(bare: boolean): string {
  const cs = getComputedStyle(document.documentElement)
  const names = bare ? [...FRAME_VARS, ...BARE_VARS] : FRAME_VARS
  const vars = names.map((n) => `--tting-task-manager-${n}:${cs.getPropertyValue(`--${n}`).trim()}`).join(';')
  const rules = bare ? `${BARE_RULES}\n${FRAME_RULES}` : FRAME_RULES
  return `:root{${vars}}\n${rules.replaceAll('var(--', 'var(--tting-task-manager-')}`
}

/** iframe 문서에 넣은 표시 규칙 */
const wired = new WeakMap<Document, HTMLStyleElement>()

const watchTheme = (f: () => void) => {
  const o = new MutationObserver(f)
  o.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
  return () => o.disconnect()
}
const useAppTheme = () => React.useSyncExternalStore(watchTheme, () => (document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light'))

/** 그 점의 글자 자리 (WebKit · Chromium 은 caretRangeFromPoint, 그 밖은 caretPositionFromPoint) */
function caretAt(d: Document, x: number, y: number): Range | null {
  if (d.caretRangeFromPoint) return d.caretRangeFromPoint(x, y)
  const p = d.caretPositionFromPoint?.(x, y)
  if (!p) return null
  const r = d.createRange()
  r.setStart(p.offsetNode, p.offset)
  return r
}

/** 그쪽 스크롤 막대가 아예 없는 문서인가 `[세로, 가로]`: `overflow: hidden` · `clip`, 막대를 숨긴 문서 */
function barless(w: Window, d: Document): [boolean, boolean] {
  const root = w.getComputedStyle(d.documentElement)
  // 창의 overflow 는 <html> 것을, 거기 없으면 <body> 것을 따른다
  const from = root.overflowX === 'visible' && root.overflowY === 'visible' && d.body ? w.getComputedStyle(d.body) : root
  const cut = (v: string) => v === 'hidden' || v === 'clip'
  const none = root.scrollbarWidth === 'none' || w.getComputedStyle(d.documentElement, '::-webkit-scrollbar').display === 'none'
  return [none || cut(from.overflowY), none || cut(from.overflowX)]
}

const LANE = 'data-tting-task-manager-lane'

/**
 * 겹쳐 뜨는 스크롤 막대 자리(판이 비운 띠)의 페이지 내용을 덮는다. 막대는 문서보다 위라 그대로 잡히고,
 * 막대가 사라진 동안 띠를 눌러도 그 밑의 링크 · 입력칸이 받지 않는다. `<body>` 밖에 두어 요소 경로(cssPath)가 달라지지 않는다.
 */
function lane(d: Document, axis: 'x' | 'y', size: number) {
  const had = d.documentElement.querySelector(`:scope > [${LANE}="${axis}"]`)
  if (size <= 0) return had?.remove()
  const el = had ?? d.documentElement.appendChild(Object.assign(d.createElement('div'), { ariaHidden: 'true' }))
  el.setAttribute(LANE, axis)
  const edge = axis === 'y' ? `top:0!important;width:${size}px!important` : `left:0!important;height:${size}px!important`
  // 페이지의 규칙(`div{…}` · `*{…}`)이 입히지 못하게 속성으로 적는다
  const css = `all:initial!important;position:fixed!important;right:0!important;bottom:0!important;${edge};z-index:2147483647!important;cursor:default!important;user-select:none!important;-webkit-user-select:none!important`
  if (el.getAttribute('style') !== css) el.setAttribute('style', css)
}

function HtmlViewer({ preview, comments, pick, onPick, focus, onText, active }: ViewerProps) {
  const t = useT()
  const got = useContent(preview.id, active)
  const frame = React.useRef<HTMLIFrameElement>(null)
  const [doc, setDoc] = React.useState<Document | null>(null)
  const html = got.data?.html ?? null
  const theme = useAppTheme()
  const addressed = React.useMemo(() => new Set((got.data?.addressed ?? []).map((c) => Number(c.slice(1)))), [got.data])
  React.useEffect(() => onText(html === null ? null : textOfHtml(html)), [html, onText])

  const wire = React.useCallback(() => {
    const d = frame.current?.contentDocument
    if (!d?.body || wired.has(d) || html === null) return
    const style = d.createElement('style')
    wired.set(d, style)
    followTheme(d.documentElement, theme)
    style.textContent = frameCss(isBare(html))
    d.head.appendChild(style)
    setDoc(d)
  }, [html, theme])
  // 앱 테마가 바뀌면 결과물에 알리고, 넘긴 색 값도 새 테마의 것으로 바꾼다
  React.useEffect(() => {
    const style = doc && wired.get(doc)
    if (!doc || !style || html === null) return
    followTheme(doc.documentElement, theme)
    style.textContent = frameCss(isBare(html))
  }, [doc, html, theme])

  // 판이 스크롤 막대를 덮으면 막대를 잡아 끌 수 없다. 막대가 자리를 차지하면 그 폭만큼,
  // 내용 위에 겹쳐 뜨는 막대면 문서가 넘치는 쪽 끝의 띠(BAR_STRIP)만큼 판을 줄인다. 띠에 걸친 요소는 고를 수 없다 (#346)
  // WebKit(macOS · Linux)은 셸의 `::-webkit-scrollbar` 규칙을 iframe 의 막대에도 입혀 막대가 늘 자리를 차지한다.
  // 겹쳐 뜨는 것은 그 규칙을 iframe 안에 입히지 않는 엔진(Chromium)이 겹침 막대를 쓸 때와, 문서가 막대 굵기를 0 으로 둘 때다
  const glass = React.useRef<HTMLDivElement>(null)
  const fit = React.useCallback(() => {
    const [g, f] = [glass.current, frame.current]
    const d = f?.contentDocument
    const view = d?.scrollingElement
    const w = f?.contentWindow
    if (!g || !f || !d || !view || !w) return
    // 띠는 화면 pt 로 잡는다: 막대는 앱을 확대 · 축소해도 굵기가 그대로다
    const zoom = Number(document.documentElement.dataset.zoom) / 100 || 1
    const [across, down] = barRoom([w.innerWidth, w.innerHeight], view, BAR_STRIP / zoom, barless(w, d))
    g.style.right = across > 0 ? `${across + f.clientLeft}px` : ''
    g.style.bottom = down > 0 ? `${down + f.clientTop}px` : ''
    // 막대가 자리를 차지할 때는 그 밑에 내용이 없다. 겹쳐 뜨는 막대의 띠 밑에는 내용이 있어, 눌러도 페이지가 받지 않게 덮는다
    lane(d, 'y', w.innerWidth > view.clientWidth ? 0 : across)
    lane(d, 'x', w.innerHeight > view.clientHeight ? 0 : down)
  }, [])

  // WebKit 은 srcDoc 의 load 가 React 가 듣기 전에 끝나기도 한다: 이미 읽혔으면 바로 단다
  React.useEffect(() => {
    if (html === null) return
    const timer = window.setInterval(() => {
      const d = frame.current?.contentDocument
      if (d?.readyState === 'complete' && d.URL === 'about:srcdoc') {
        window.clearInterval(timer)
        wire()
        fit()
      }
    }, 50)
    const ro = new ResizeObserver(fit)
    if (frame.current) ro.observe(frame.current)
    return () => {
      window.clearInterval(timer)
      ro.disconnect()
    }
  }, [html, wire, fit])
  useQuotePaint(doc?.defaultView, doc?.body, quoteGroups(comments, addressed, pick))
  React.useEffect(() => {
    if (!doc) return
    doc.querySelectorAll('[data-tting-task-manager-cm],[data-tting-task-manager-pick]').forEach((e) => {
      e.removeAttribute('data-tting-task-manager-cm')
      e.removeAttribute('data-tting-task-manager-done')
      e.removeAttribute('data-tting-task-manager-pick')
    })
    for (const c of comments) {
      if (!c.anchor || c.quote) continue
      const el = doc.querySelector(anchorSelector(c.anchor))
      if (!el) continue
      el.setAttribute('data-tting-task-manager-cm', `c${c.n}`)
      if (['addressed', 'declined'].includes(stateOf(c, addressed))) el.setAttribute('data-tting-task-manager-done', '')
    }
    if (pick?.anchor && !pick.quote) doc.querySelector(anchorSelector(pick.anchor))?.setAttribute('data-tting-task-manager-pick', '')
  }, [doc, comments, pick, addressed])
  React.useEffect(() => {
    if (!focus || !doc) return
    const c = comments.find((x) => x.n === focus.n)
    flashEl(c?.anchor && !c.quote ? doc.querySelector(anchorSelector(c.anchor)) : null)
  }, [focus, doc, comments])

  // 스크립트를 끈 iframe 안의 이벤트는 WebKit 이 셸에 넘기지 않는다: 위에 얹은 판이 받아 좌표로 요소 · 글자를 찾는다
  const press = React.useRef<{ x: number; y: number; from: Range | null; moved: boolean } | null>(null)
  const hover = React.useRef<Element | null>(null)
  const at = (e: { clientX: number; clientY: number }): [number, number] => {
    const f = frame.current!
    const r = f.getBoundingClientRect()
    return [e.clientX - r.left - f.clientLeft, e.clientY - r.top - f.clientTop]
  }
  const elAt = (d: Document, [x, y]: [number, number]) => {
    const el = d.elementFromPoint(x, y)
    return !el || el === d.body || el === d.documentElement || el.hasAttribute(LANE) ? null : el
  }
  const setHover = (el: Element | null) => {
    if (hover.current === el) return
    hover.current?.removeAttribute('data-tting-task-manager-hover')
    el?.setAttribute('data-tting-task-manager-hover', '')
    hover.current = el
  }
  // 누른 때의 문서를 바로 읽는다: 읽힌 뒤 상태가 오기 전에 눌러도 놓치지 않는다
  const live = () => {
    const d = frame.current?.contentDocument
    if (!d?.body || d.URL !== 'about:srcdoc') return null
    wire()
    return d
  }
  const down = (e: React.PointerEvent) => {
    const doc = live()
    if (!doc || e.button !== 0) return
    e.currentTarget.setPointerCapture(e.pointerId)
    doc.defaultView?.getSelection()?.removeAllRanges()
    press.current = { x: e.clientX, y: e.clientY, from: caretAt(doc, ...at(e)), moved: false }
  }
  const move = (e: React.PointerEvent) => {
    const doc = live()
    if (!doc) return
    const p = press.current
    if (!p) return setHover(elAt(doc, at(e)))
    if (!p.moved && Math.hypot(e.clientX - p.x, e.clientY - p.y) < 4) return
    p.moved = true
    setHover(null)
    const to = caretAt(doc, ...at(e))
    if (!p.from || !to) return
    const [a, b] = p.from.compareBoundaryPoints(Range.START_TO_START, to) <= 0 ? [p.from, to] : [to, p.from]
    const r = doc.createRange()
    r.setStart(a.startContainer, a.startOffset)
    r.setEnd(b.startContainer, b.startOffset)
    const sel = doc.defaultView?.getSelection()
    sel?.removeAllRanges()
    sel?.addRange(r)
  }
  const up = (e: React.PointerEvent) => {
    const p = press.current
    press.current = null
    const doc = live()
    const w = doc?.defaultView
    if (!doc || !w || !p) return
    if (p.moved) {
      const q = selectedQuote(w, doc.body)
      if (q) onPick({ quote: q.quote })
      return
    }
    const el = elAt(doc, at(e))
    if (!el) return
    const a = el.closest('[data-anchor]')
    onPick({ anchor: a ? (a.getAttribute('data-anchor') ?? '') : `css:${cssPath(el)}` })
  }

  // 휠은 판이 받아 문서를 굴리고 거기서 끝낸다: 넘기면 WKWebView 가 스크롤되지 않는 앱 화면 전체를 함께 민다
  const shown = html !== null
  const left = React.useRef<[number, number]>([0, 0])
  React.useEffect(() => {
    const el = glass.current
    if (!el) return
    const wheel = (e: WheelEvent) => {
      const d = frame.current?.contentDocument
      if (!d?.body || d.URL !== 'about:srcdoc') return
      e.preventDefault()
      if (d.defaultView) left.current = rollBy(d.defaultView, e.deltaX, e.deltaY, left.current)
      fit()
    }
    el.addEventListener('wheel', wheel, { passive: false })
    return () => el.removeEventListener('wheel', wheel)
  }, [shown, fit])

  if (html === null) return <Loading error={got.error} reload={got.reload} />
  return (
    <div className="flex h-full flex-col bg-muted p-3">
      <div className="relative min-h-0 flex-1">
        <iframe
          ref={frame}
          key={html}
          title={t('chat.preview')}
          sandbox="allow-same-origin"
          srcDoc={html}
          onLoad={() => (wire(), fit())}
          tabIndex={-1}
          className="absolute inset-0 size-full rounded-lg border border-line bg-panel"
          data-testid="preview-frame"
        />
        <div
          ref={glass}
          className="absolute inset-0 cursor-pointer touch-none"
          data-testid="preview-glass"
          onPointerEnter={fit}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={() => (press.current = null)}
          onPointerLeave={() => setHover(null)}
        />
      </div>
    </div>
  )
}

function useFile(id: string, active: boolean) {
  const got = useLatest('preview.file', { id }, { active, scopes: ['previews'] })
  const [bytes, setBytes] = React.useState<Uint8Array | null>(null)
  const url = got.data?.url
  React.useEffect(() => {
    if (!url) return
    let gone = false
    void bytesOf(url).then((b) => !gone && setBytes(b))
    return () => {
      gone = true
    }
  }, [url])
  return { url, bytes, error: got.error, reload: got.reload }
}

function marksOf(list: PreviewComment[], addressed: ReadonlySet<number>, pick: Pick | null, label: (n: number) => string, page?: number): SurfaceMark[] {
  const out: SurfaceMark[] = list
    .filter((c) => c.rect && (page === undefined || c.page === page))
    .map((c) => ({
      key: `c${c.n}`,
      label: label(c.n),
      kind: c.mark === 'pin' ? 'pin' : c.mark === 'text' ? 'text' : 'rect',
      rect: c.rect!,
      tone: toneOf(stateOf(c, addressed)),
      text: c.body,
      title: c.body,
    }))
  if (pick?.rect && (page === undefined || pick.page === page)) out.push({ key: 'pick', label: '+', kind: pick.mark === 'pin' ? 'pin' : 'rect', rect: pick.rect, tone: 'new' })
  return out
}

function PdfViewer({ preview, comments, pick, onPick, focus, active }: ViewerProps) {
  const t = useT()
  const file = useFile(preview.id, active)
  const [tool, setTool] = React.useState<'text' | 'rect'>('text')
  const [failed, setFailed] = React.useState<string | null>(null)
  const [root, setRoot] = React.useState<HTMLDivElement | null>(null)
  const none = React.useMemo(() => new Set<number>(), [])
  useQuotePaint(window, root, quoteGroups(comments, none, pick))
  React.useEffect(() => {
    if (!focus || !root) return
    const c = comments.find((x) => x.n === focus.n)
    if (c?.page) flashEl(root.querySelector(`[data-page="${c.page}"] [data-mark="c${c.n}"]`) ?? root.querySelector(`[data-page="${c.page}"]`))
  }, [focus, root, comments])
  if (file.error || failed) return <ErrorLine className="p-4" onRetry={file.reload} retryLabel={t('common.retry')}>{file.error ?? failed}</ErrorLine>
  const label = (n: number) => `c${n}`
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-line bg-bg px-3 py-1.5">
        <span className="min-w-0 flex-1 truncate text-meta text-ink2">{t(tool === 'rect' ? 'chat.comment_hint_pdf_rect' : 'chat.comment_hint_pdf')}</span>
        <Segmented
          aria-label={t('chat.comment_tool')}
          value={tool}
          onChange={setTool}
          options={[
            { value: 'text', label: t('chat.tool_text'), icon: <Type /> },
            { value: 'rect', label: t('chat.tool_rect'), icon: <SquareDashed /> },
          ]}
        />
      </div>
      <div className="min-h-0 flex-1 overflow-auto bg-muted p-4" data-testid="output-pdf">
        {file.bytes ? (
          <div ref={setRoot}>
            <PdfPages
              data={file.bytes}
              onError={setFailed}
              onText={tool === 'text' ? (quote, page) => onPick({ quote, page }) : undefined}
              overlay={(page) =>
                tool === 'rect' ? (
                  <MarkSurface
                    className="absolute inset-0 z-20"
                    mode="rect"
                    marks={marksOf(comments, none, pick, label, page)}
                    onRect={(rect) => onPick({ page, rect, mark: 'rect' })}
                  >
                    <span />
                  </MarkSurface>
                ) : (
                  <MarkLayer marks={marksOf(comments, none, pick, label, page)} />
                )
              }
            />
          </div>
        ) : (
          <SkeletonList rows={6} />
        )}
      </div>
    </div>
  )
}

function ImageViewer({ preview, comments, pick, onPick, onAddText, focus, active }: ViewerProps) {
  const t = useT()
  const file = useFile(preview.id, active)
  const [tool, setTool] = React.useState<'pin' | 'rect' | 'text'>('rect')
  const [textAt, setTextAt] = React.useState<[number, number] | null>(null)
  const [draft, setDraft] = React.useState('')
  const box = React.useRef<HTMLDivElement>(null)
  const none = React.useMemo(() => new Set<number>(), [])
  React.useEffect(() => {
    if (focus) flashEl(box.current?.querySelector(`[data-mark="c${focus.n}"]`))
  }, [focus])
  if (file.error) return <ErrorLine className="p-4" onRetry={file.reload} retryLabel={t('common.retry')}>{file.error}</ErrorLine>
  const submit = async () => {
    if (!textAt || !draft.trim()) return
    if (await onAddText(textAt, draft.trim())) {
      setTextAt(null)
      setDraft('')
    }
  }
  const hint = tool === 'text' ? 'chat.comment_hint_image_text' : tool === 'pin' ? 'chat.comment_hint_image_pin' : 'chat.comment_hint_image_rect'
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 items-center gap-2 border-b border-line bg-bg px-3 py-1.5">
        <span className="min-w-0 flex-1 truncate text-meta text-ink2">{t(hint)}</span>
        <Segmented
          aria-label={t('chat.comment_tool')}
          value={tool}
          onChange={(v) => {
            setTool(v)
            setTextAt(null)
          }}
          options={[
            { value: 'pin', label: t('chat.tool_pin'), icon: <MapPin /> },
            { value: 'rect', label: t('chat.tool_rect'), icon: <SquareDashed /> },
            { value: 'text', label: t('chat.tool_note'), icon: <Type /> },
          ]}
        />
      </div>
      <div ref={box} className="flex min-h-0 flex-1 items-start justify-center overflow-auto bg-muted p-6" data-testid="output-image">
        {file.url ? (
          <MarkSurface
            className="inline-block rounded-sm border border-line bg-paper"
            mode={tool}
            marks={marksOf(comments, none, pick, (n) => `c${n}`)}
            onRect={(rect) => onPick({ rect, mark: 'rect' })}
            onPoint={(pt) => (tool === 'pin' ? onPick({ rect: [pt[0], pt[1], 0, 0], mark: 'pin' }) : (setTextAt(pt), setDraft('')))}
            textInput={
              textAt
                ? {
                    at: textAt,
                    value: draft,
                    onChange: setDraft,
                    onSubmit: () => void submit(),
                    onCancel: () => setTextAt(null),
                    label: t('chat.mark_text_label'),
                    placeholder: t('chat.mark_text_placeholder'),
                  }
                : null
            }
          >
            <img src={file.url} alt={preview.name} draggable={false} className="block max-w-full select-none" />
          </MarkSurface>
        ) : (
          <SkeletonList rows={4} className="w-full" />
        )}
      </div>
    </div>
  )
}
