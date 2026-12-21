// 그림 + 겹침 마크. press 는 강조 실선(그림당 1개), look 은 점선. 꼬리표는 위/아래 띠에 겹치지 않게 놓고 선으로 잇는다.
import * as React from 'react'
import { cn } from '../lib/cn'

export interface FigureMark {
  /** [x, y, w, h] — 원본 그림 픽셀 */
  box: [number, number, number, number]
  kind: 'press' | 'look'
  label: string
}

interface PlacedTag {
  i: number
  band: 'top' | 'bottom'
  row: number
  x: number
  w: number
  /** 연결선이 닿는 마크 쪽 점 (화면 px) */
  ax: number
  ay: number
}

const TAG_H = 22
const ROW_GAP = 6
const GAP = 8

/** 글자 폭 어림 (한글은 넓게) */
function tagWidth(label: string): number {
  let w = 0
  for (const ch of label) w += /[ㄱ-힝぀-ヿ一-鿿]/.test(ch) ? 12 : 7
  return Math.round(w + 18)
}

/** 꼬리표 배치: 마크 중심이 위 절반이면 위 띠, 아니면 아래 띠. 띠 안에서 x 순으로 겹치지 않게 밀고, 넘치면 다음 줄. */
function placeTags(marks: FigureMark[], imgW: number, imgH: number, viewW: number): PlacedTag[] {
  const s = viewW / imgW
  const out: PlacedTag[] = []
  for (const band of ['top', 'bottom'] as const) {
    const ms = marks
      .map((m, i) => ({ m, i, cx: (m.box[0] + m.box[2] / 2) * s }))
      .filter(({ m }) => ((m.box[1] + m.box[3] / 2) < imgH / 2 ? 'top' : 'bottom') === band)
      .sort((a, b) => a.cx - b.cx)
    const rowsRight: number[] = []
    for (const { m, i, cx } of ms) {
      const w = tagWidth(m.label)
      const want = Math.min(Math.max(0, cx - w / 2), Math.max(0, viewW - w))
      let row = rowsRight.findIndex((r) => want >= r + GAP)
      let x = want
      if (row < 0) {
        const last = rowsRight.length - 1
        if (last >= 0 && rowsRight[last]! + GAP + w <= viewW) {
          row = last
          x = rowsRight[last]! + GAP
        } else {
          row = rowsRight.length
          rowsRight.push(-Infinity)
          x = want
        }
      }
      rowsRight[row] = x + w
      const ax = cx
      const ay = band === 'top' ? m.box[1] * s : (m.box[1] + m.box[3]) * s
      out.push({ i, band, row, x, w, ax, ay })
    }
  }
  return out
}

export function MarkedFigure({
  src,
  alt,
  width,
  height,
  marks,
  caption = true,
  className,
}: {
  src: string
  alt: string
  width: number
  height: number
  marks: FigureMark[]
  /** `false` 면 `alt` 를 그림 아래에 적지 않는다 (바로 위에 같은 글이 있을 때) */
  caption?: boolean
  className?: string
}) {
  const ref = React.useRef<HTMLDivElement>(null)
  const [viewW, setViewW] = React.useState(0)
  React.useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(() => setViewW(el.clientWidth))
    ro.observe(el)
    setViewW(el.clientWidth)
    return () => ro.disconnect()
  }, [])
  const s = viewW ? viewW / width : 0
  const imgH = height * s
  const tags = viewW ? placeTags(marks, width, height, viewW) : []
  const rows = (band: 'top' | 'bottom') => tags.filter((t) => t.band === band).reduce((n, t) => Math.max(n, t.row + 1), 0)
  const topH = rows('top') * (TAG_H + ROW_GAP) + (rows('top') ? 10 : 0)
  const botH = rows('bottom') * (TAG_H + ROW_GAP) + (rows('bottom') ? 10 : 0)
  const tagY = (t: PlacedTag) => (t.band === 'top' ? t.row * (TAG_H + ROW_GAP) : topH + imgH + 10 + t.row * (TAG_H + ROW_GAP))

  return (
    <figure className={cn('my-3', className)}>
      <div ref={ref} className="relative w-full" style={{ height: viewW ? topH + imgH + botH : undefined }}>
        {viewW ? (
          <>
            <img
              src={src}
              alt={alt}
              className="absolute left-0 w-full rounded-md border border-line"
              style={{ top: topH, height: imgH }}
            />
            {marks.map((m, i) => (
              <div
                key={i}
                aria-hidden
                className={cn('absolute rounded-sm', m.kind === 'press' ? 'border-2 border-accent' : 'border-2 border-dashed border-ink2')}
                style={{ left: m.box[0] * s - 3, top: topH + m.box[1] * s - 3, width: m.box[2] * s + 6, height: m.box[3] * s + 6 }}
              />
            ))}
            <svg aria-hidden className="pointer-events-none absolute inset-0 overflow-visible" width={viewW} height={topH + imgH + botH}>
              {tags.map((t) => {
                const y = tagY(t)
                const fromY = t.band === 'top' ? y + TAG_H : y
                const toY = topH + t.ay + (t.band === 'top' ? -3 : 3)
                const fromX = Math.min(Math.max(t.ax, t.x + 8), t.x + t.w - 8)
                return (
                  <line
                    key={t.i}
                    x1={fromX}
                    y1={fromY}
                    x2={t.ax}
                    y2={toY}
                    className={marks[t.i]!.kind === 'press' ? 'stroke-accent' : 'stroke-ink2'}
                    strokeWidth={1}
                  />
                )
              })}
            </svg>
            {tags.map((t) => (
              <span
                key={t.i}
                className={cn(
                  'absolute inline-flex items-center justify-center rounded-sm border px-2 text-meta whitespace-nowrap',
                  marks[t.i]!.kind === 'press' ? 'border-accent bg-accent-soft font-medium text-ink' : 'border-line bg-panel text-ink2',
                )}
                style={{ left: t.x, top: tagY(t), width: t.w, height: TAG_H }}
              >
                {marks[t.i]!.label}
              </span>
            ))}
          </>
        ) : null}
      </div>
      {caption && alt ? <figcaption className="mt-1.5 text-meta text-ink2">{alt}</figcaption> : null}
    </figure>
  )
}
