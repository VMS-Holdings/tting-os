// 결과물 미리 보기 부품: 그림 · PDF 쪽 위의 표시(영역 · 점 · 글)와 그것을 그리는 면, pdf.js 로 그린 쪽.
// 좌표는 모두 그 면의 0~1 비율 [x, y, w, h] (점 · 글은 w = h = 0).
import * as React from 'react'
import { cn } from '../lib/cn'

export type MarkTone = 'new' | 'draft' | 'sent' | 'addressed' | 'declined'
export type MarkKind = 'rect' | 'pin' | 'text'
export type Rect = [number, number, number, number]

export interface SurfaceMark {
  key: string
  /** 꼬리표 (`c3`) */
  label: string
  kind: MarkKind
  rect: Rect
  tone: MarkTone
  /** 글 표시의 내용 */
  text?: string
  title?: string
  onClick?: () => void
}

const TONE: Record<MarkTone, { box: string; tag: string }> = {
  new: { box: 'border-warn bg-warn-soft/40', tag: 'bg-warn text-ink' },
  draft: { box: 'border-accent bg-accent-soft/30', tag: 'bg-accent text-on-accent' },
  sent: { box: 'border-ink2 bg-transparent', tag: 'bg-ink2 text-bg' },
  addressed: { box: 'border-ok bg-transparent', tag: 'bg-ok text-bg' },
  declined: { box: 'border-warn bg-transparent', tag: 'bg-warn text-ink' },
}

const pct = (v: number) => `${Math.round(v * 10000) / 100}%`
const clamp = (v: number) => Math.min(1, Math.max(0, v))

function Tag({ tone, children }: { tone: MarkTone; children: React.ReactNode }) {
  return <b className={cn('inline-grid h-4.5 min-w-5 place-items-center rounded-full px-1.5 font-mono text-min font-semibold', TONE[tone].tag)}>{children}</b>
}

/** 면 위의 표시들. 부모는 `relative` */
export function MarkLayer({ marks }: { marks: SurfaceMark[] }) {
  return (
    <div className="pointer-events-none absolute inset-0 z-10">
      {marks.map((m) => {
        const style: React.CSSProperties = { left: pct(m.rect[0]), top: pct(m.rect[1]) }
        const click = m.onClick
          ? {
              role: 'button' as const,
              tabIndex: 0,
              onClick: (e: React.MouseEvent) => {
                e.stopPropagation()
                m.onClick?.()
              },
            }
          : {}
        if (m.kind === 'rect')
          return (
            <div
              key={m.key}
              title={m.title}
              data-mark={m.key}
              className={cn('absolute rounded-sm border-2 border-dashed', TONE[m.tone].box, m.onClick && 'pointer-events-auto cursor-pointer')}
              style={{ ...style, width: pct(m.rect[2]), height: pct(m.rect[3]) }}
              {...click}
            >
              <span className="absolute -top-2.5 -left-2.5">
                <Tag tone={m.tone}>{m.label}</Tag>
              </span>
            </div>
          )
        if (m.kind === 'text')
          return (
            <div
              key={m.key}
              title={m.title}
              data-mark={m.key}
              className={cn(
                'absolute flex max-w-[60%] -translate-y-1/2 items-center gap-1.5 rounded-md border bg-warn-soft py-0.5 pr-2 pl-1 text-meta font-medium text-ink shadow-card',
                m.tone === 'addressed' ? 'border-ok' : 'border-warn',
                m.onClick && 'pointer-events-auto cursor-pointer',
              )}
              style={style}
              {...click}
            >
              <Tag tone={m.tone}>{m.label}</Tag>
              <span className="truncate">{m.text}</span>
            </div>
          )
        return (
          <div
            key={m.key}
            title={m.title}
            data-mark={m.key}
            className={cn('absolute -translate-x-1/2 -translate-y-full', m.onClick && 'pointer-events-auto cursor-pointer')}
            style={style}
            {...click}
          >
            <Tag tone={m.tone}>{m.label}</Tag>
          </div>
        )
      })}
    </div>
  )
}

export interface MarkTextInput {
  at: [number, number]
  value: string
  onChange: (v: string) => void
  onSubmit: () => void
  onCancel: () => void
  label: string
  placeholder?: string
}

/** 표시를 그리는 면: `rect` 는 끌어서 네모, `pin` · `text` 는 누른 점. 그 밖은 글 고르기를 막지 않는다 */
export function MarkSurface({
  mode,
  marks,
  onRect,
  onPoint,
  textInput,
  className,
  children,
  ...rest
}: {
  mode: MarkKind | null
  marks: SurfaceMark[]
  onRect?: (r: Rect) => void
  onPoint?: (p: [number, number]) => void
  textInput?: MarkTextInput | null
  className?: string
  children: React.ReactNode
} & Omit<React.HTMLAttributes<HTMLDivElement>, 'children'>) {
  const ref = React.useRef<HTMLDivElement>(null)
  const [drag, setDrag] = React.useState<{ x: number; y: number; rect: Rect | null } | null>(null)
  const at = (e: React.PointerEvent): [number, number] => {
    const r = ref.current!.getBoundingClientRect()
    return [clamp((e.clientX - r.left) / r.width), clamp((e.clientY - r.top) / r.height)]
  }
  const down = (e: React.PointerEvent) => {
    if (!mode || e.button !== 0 || (e.target as Element).closest('input,[role=button]')) return
    e.preventDefault()
    ref.current?.setPointerCapture(e.pointerId)
    const [x, y] = at(e)
    setDrag({ x, y, rect: null })
  }
  const move = (e: React.PointerEvent) => {
    if (!drag || mode !== 'rect') return
    const [x, y] = at(e)
    setDrag({ ...drag, rect: [Math.min(x, drag.x), Math.min(y, drag.y), Math.abs(x - drag.x), Math.abs(y - drag.y)] })
  }
  const up = (e: React.PointerEvent) => {
    if (!drag) return
    const d = drag
    setDrag(null)
    if (mode === 'rect') {
      if (d.rect && d.rect[2] > 0.01 && d.rect[3] > 0.01) onRect?.(d.rect.map((v) => Math.round(v * 1000) / 1000) as Rect)
      return
    }
    const [x, y] = at(e)
    if (Math.abs(x - d.x) + Math.abs(y - d.y) < 0.02) onPoint?.([Math.round(x * 1000) / 1000, Math.round(y * 1000) / 1000])
  }
  const live: SurfaceMark[] = drag?.rect ? [{ key: 'drag', label: '+', kind: 'rect', rect: drag.rect, tone: 'new' }] : []
  return (
    <div
      ref={ref}
      className={cn('relative', mode === 'rect' || mode === 'pin' ? 'cursor-crosshair select-none' : mode === 'text' ? 'cursor-text select-none' : undefined, className)}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      {...rest}
    >
      {children}
      <MarkLayer marks={[...marks, ...live]} />
      {textInput ? (
        <div
          className="absolute z-20 flex -translate-y-1/2 items-center gap-1.5 rounded-md border border-warn bg-warn-soft py-0.5 pr-2 pl-1 text-meta text-ink shadow-card"
          style={{ left: pct(textInput.at[0]), top: pct(textInput.at[1]) }}
        >
          <Tag tone="new">+</Tag>
          <input
            autoFocus
            aria-label={textInput.label}
            placeholder={textInput.placeholder}
            value={textInput.value}
            onChange={(e) => textInput.onChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                e.preventDefault()
                textInput.onSubmit()
              }
              if (e.key === 'Escape') textInput.onCancel()
            }}
            className="w-56 bg-transparent font-medium text-ink outline-none placeholder:text-ink2"
          />
        </div>
      ) : null}
    </div>
  )
}

type PdfModule = typeof import('pdfjs-dist')
let pdfjs: Promise<PdfModule> | null = null
/** pdf.js 는 처음 쓸 때 읽는다 (worker 도 같은 묶음에서) */
export function loadPdfjs(): Promise<PdfModule> {
  pdfjs ??= Promise.all([import('pdfjs-dist'), import('pdfjs-dist/build/pdf.worker.min.mjs?url')]).then(([m, w]) => {
    m.GlobalWorkerOptions.workerSrc = w.default
    return m
  })
  return pdfjs
}

/** 쪽이 많은 PDF 도 처음 이만큼만 그린다 */
const PAGE_LIMIT = 200

/** PDF 쪽들을 칸 폭에 맞춰 그림 + 글자 층으로 그린다. 쪽마다 `overlay(쪽)` 을 얹는다 */
export function PdfPages({
  data,
  overlay,
  onText,
  onError,
  className,
  pageClassName,
}: {
  data: Uint8Array
  overlay?: (page: number) => React.ReactNode
  /** 글을 고르면 (고른 글, 쪽) */
  onText?: (quote: string, page: number) => void
  onError?: (message: string) => void
  className?: string
  pageClassName?: string
}) {
  const box = React.useRef<HTMLDivElement>(null)
  const [doc, setDoc] = React.useState<import('pdfjs-dist').PDFDocumentProxy | null>(null)
  const [sizes, setSizes] = React.useState<{ w: number; h: number }[]>([])
  const [width, setWidth] = React.useState(0)
  React.useEffect(() => {
    let gone = false
    let loading: import('pdfjs-dist').PDFDocumentLoadingTask | null = null
    void loadPdfjs()
      .then((m) => {
        loading = m.getDocument({ data: data.slice() })
        return loading.promise
      })
      .then(async (d) => {
        if (gone) return
        const n = Math.min(d.numPages, PAGE_LIMIT)
        const out: { w: number; h: number }[] = []
        for (let i = 1; i <= n; i++) {
          const v = (await d.getPage(i)).getViewport({ scale: 1 })
          out.push({ w: v.width, h: v.height })
        }
        if (gone) return
        setSizes(out)
        setDoc(d)
      })
      .catch((e: unknown) => onError?.(e instanceof Error ? e.message : String(e)))
    return () => {
      gone = true
      void (loading as import('pdfjs-dist').PDFDocumentLoadingTask | null)?.destroy()
    }
  }, [data, onError])
  React.useEffect(() => {
    const el = box.current
    if (!el) return
    const ro = new ResizeObserver(() => setWidth(Math.floor(el.clientWidth)))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const pickText = () => {
    const s = window.getSelection()
    const q = s?.toString().replace(/\s+/g, ' ').trim()
    if (!s || !q || q.length < 2 || !box.current?.contains(s.anchorNode)) return
    const node = s.anchorNode instanceof Element ? s.anchorNode : s.anchorNode?.parentElement
    const page = Number(node?.closest('[data-page]')?.getAttribute('data-page'))
    if (page) {
      onText?.(q.slice(0, 200), page)
      s.removeAllRanges()
    }
  }
  return (
    <div ref={box} className={cn('flex flex-col items-center gap-4', className)} onMouseUp={onText ? pickText : undefined}>
      {doc && width
        ? sizes.map((s, i) => (
            <PdfPage key={i} doc={doc} n={i + 1} size={s} width={Math.min(width, 900)} className={pageClassName}>
              {overlay?.(i + 1)}
            </PdfPage>
          ))
        : null}
    </div>
  )
}

function PdfPage({
  doc,
  n,
  size,
  width,
  className,
  children,
}: {
  doc: import('pdfjs-dist').PDFDocumentProxy
  n: number
  size: { w: number; h: number }
  width: number
  className?: string
  children?: React.ReactNode
}) {
  const canvas = React.useRef<HTMLCanvasElement>(null)
  const text = React.useRef<HTMLDivElement>(null)
  const scale = width / size.w
  React.useEffect(() => {
    let task: { cancel: () => void } | null = null
    let gone = false
    void (async () => {
      const m = await loadPdfjs()
      const page = await doc.getPage(n)
      if (gone || !canvas.current || !text.current) return
      const vp = page.getViewport({ scale })
      const ratio = window.devicePixelRatio || 1
      const c = canvas.current
      c.width = Math.floor(vp.width * ratio)
      c.height = Math.floor(vp.height * ratio)
      const r = page.render({ canvas: c, viewport: page.getViewport({ scale: scale * ratio }) })
      task = r
      await r.promise.catch(() => undefined)
      if (gone || !text.current) return
      text.current.replaceChildren()
      await new m.TextLayer({ textContentSource: page.streamTextContent(), container: text.current, viewport: vp }).render()
    })()
    return () => {
      gone = true
      task?.cancel()
    }
  }, [doc, n, scale])
  const vars = { '--total-scale-factor': String(scale), '--scale-round-x': '1px', '--scale-round-y': '1px' } as React.CSSProperties
  return (
    <div data-page={n} className={cn('relative shrink-0 bg-paper shadow-card', className)} style={{ ...vars, width: Math.round(size.w * scale), height: Math.round(size.h * scale) }}>
      <canvas ref={canvas} aria-hidden className="absolute inset-0 size-full" />
      <div ref={text} className="textLayer" />
      {children}
    </div>
  )
}
