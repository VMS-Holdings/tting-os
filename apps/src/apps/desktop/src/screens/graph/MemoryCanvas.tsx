// 그래프 캔버스: 군집 배치 · 곡선 에고넷 · 이동/확대 · 가리키기/고르기 (색은 Graph 팔레트 토큰)
import { GRAPH_EDGE_TOKENS, GRAPH_TOKENS, type GraphEdgeKind, graphKindOf, readTokenColors } from '@tting-task-manager/ui'
import * as React from 'react'
import type { GraphEdge } from '../../api-types'
import { curveControl, fitView, type Layout } from './layout'

export interface CanvasApi {
  fit: () => void
  zoom: (f: number) => void
  flyTo: (x: number, y: number, r: number) => void
}

type View = { x: number; y: number; k: number }

/** 토큰 → 캔버스가 쓰는 색 */
function readCanvasColors(theme: 'light' | 'dark') {
  return {
    node: readTokenColors(GRAPH_TOKENS.map((k) => `graph-${k}` as const), theme),
    edge: readTokenColors(GRAPH_EDGE_TOKENS.map((k) => `graph-edge-${k}` as const), theme),
    ...readTokenColors(['ink', 'ink2', 'panel', 'hover'] as const, theme),
  }
}
type CanvasColors = ReturnType<typeof readCanvasColors>

const isEdgeKind = (k: string): k is GraphEdgeKind => GRAPH_EDGE_TOKENS.some((x) => x === k)
const edgeColor = (c: CanvasColors, kind: string) => c.edge[`graph-edge-${isEdgeKind(kind) ? kind : 'contains'}`]

export function MemoryCanvas({
  layout,
  edges,
  clusterLabels,
  selected,
  onSelect,
  semantic,
  edgeKinds,
  theme,
  apiRef,
  label,
}: {
  layout: Layout
  edges: GraphEdge[]
  clusterLabels: Map<string, string>
  selected: string | null
  onSelect: (key: string | null) => void
  /** 추론된(시맨틱) 선도 그리기 */
  semantic: boolean
  edgeKinds: Set<string>
  theme: 'light' | 'dark'
  apiRef: React.Ref<CanvasApi>
  label: string
}) {
  const wrap = React.useRef<HTMLDivElement>(null)
  const canvas = React.useRef<HTMLCanvasElement>(null)
  const view = React.useRef<View>({ x: 0, y: 0, k: 1 })
  const size = React.useRef({ w: 0, h: 0 })
  const [hover, setHover] = React.useState<string | null>(null)
  const colors = React.useMemo(() => readCanvasColors(theme), [theme])
  const frame = React.useRef(0)
  const fitted = React.useRef(false)

  const visibleEdges = React.useMemo(
    () => edges.filter((e) => (e.inferred ? semantic : edgeKinds.has(e.kind)) && layout.byKey.has(e.src) && layout.byKey.has(e.dst)),
    [edges, semantic, edgeKinds, layout],
  )
  const neighbors = React.useMemo(() => {
    const m = new Map<string, Set<string>>()
    for (const e of visibleEdges) {
      if (!m.has(e.src)) m.set(e.src, new Set())
      if (!m.has(e.dst)) m.set(e.dst, new Set())
      m.get(e.src)!.add(e.dst)
      m.get(e.dst)!.add(e.src)
    }
    return m
  }, [visibleEdges])

  const draw = React.useCallback(() => {
    const cv = canvas.current
    if (!cv) return
    const ctx = cv.getContext('2d')
    if (!ctx) return
    const dpr = window.devicePixelRatio || 1
    const { w, h } = size.current
    const v = view.current
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, w, h)
    ctx.setTransform(dpr * v.k, 0, 0, dpr * v.k, dpr * v.x, dpr * v.y)

    const focus = hover ?? selected
    const ego = focus ? (neighbors.get(focus) ?? new Set<string>()) : null

    // 군집 바탕 원 + 이름
    for (const c of layout.clusters) {
      ctx.beginPath()
      ctx.arc(c.x, c.y, c.r, 0, Math.PI * 2)
      ctx.fillStyle = colors.hover
      ctx.fill()
    }

    // 선: 평소엔 옅게 직선, 에고넷은 진하게 곡선
    ctx.lineCap = 'round'
    for (const e of visibleEdges) {
      const a = layout.byKey.get(e.src)!
      const b = layout.byKey.get(e.dst)!
      const inEgo = focus && (e.src === focus || e.dst === focus)
      ctx.globalAlpha = focus ? (inEgo ? 1 : 0.12) : e.kind === 'contains' ? 0.8 : 0.45
      ctx.strokeStyle = e.inferred ? colors.ink2 : edgeColor(colors, e.kind)
      ctx.lineWidth = (inEgo ? 1.6 : 0.8) / Math.max(0.6, v.k)
      ctx.setLineDash(e.inferred ? [3 / v.k, 3 / v.k] : [])
      ctx.beginPath()
      ctx.moveTo(a.x, a.y)
      if (inEgo || a.node.cluster !== b.node.cluster) {
        const [cx, cy] = curveControl(a.x, a.y, b.x, b.y)
        ctx.quadraticCurveTo(cx, cy, b.x, b.y)
      } else ctx.lineTo(b.x, b.y)
      ctx.stroke()
    }
    ctx.setLineDash([])
    ctx.globalAlpha = 1

    // 노드
    for (const p of layout.nodes) {
      const dim = focus && p.key !== focus && !ego?.has(p.key)
      ctx.globalAlpha = dim ? 0.25 : 1
      ctx.beginPath()
      ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2)
      ctx.fillStyle = colors.node[`graph-${graphKindOf(p.node.type)}`]
      ctx.fill()
      if (p.key === selected) {
        ctx.lineWidth = 2 / v.k
        ctx.strokeStyle = colors.ink
        ctx.beginPath()
        ctx.arc(p.x, p.y, p.r + 3 / v.k, 0, Math.PI * 2)
        ctx.stroke()
      }
    }
    ctx.globalAlpha = 1

    // 글자는 화면 좌표로 (배율과 상관없이 같은 크기)
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.textBaseline = 'middle'
    ctx.font = '600 12px -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", sans-serif'
    ctx.textAlign = 'center'
    for (const c of layout.clusters) {
      const name = clusterLabels.get(c.id)
      if (!name) continue
      const sx = c.x * v.k + v.x
      const sy = (c.y - c.r) * v.k + v.y - 10
      ctx.fillStyle = colors.ink2
      ctx.fillText(name, sx, sy)
    }
    ctx.textAlign = 'left'
    ctx.font = '12px -apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", sans-serif'
    const labelled = layout.nodes.filter((p) =>
      focus ? p.key === focus || ego?.has(p.key) : p.key === selected || (v.k > 1.6 ? p.degree >= 2 : p.degree >= 6),
    )
    // 가리킨 것 → 이웃(연결 많은 순) 차례로, 겹치는 이름표는 건너뛴다
    labelled.sort((a, b) => Number(b.key === focus) - Number(a.key === focus) || b.degree - a.degree)
    const taken: [number, number, number, number][] = []
    for (const p of labelled) {
      const sx = p.x * v.k + v.x + p.r * v.k + 5
      const sy = p.y * v.k + v.y
      if (sx < -200 || sx > w + 10 || sy < -10 || sy > h + 10) continue
      const text = p.node.title.length > 28 ? `${p.node.title.slice(0, 27)}…` : p.node.title
      const tw = ctx.measureText(text).width
      const box: [number, number, number, number] = [sx - 3, sy - 9, sx + tw + 3, sy + 9]
      if (taken.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1])) continue
      taken.push(box)
      ctx.fillStyle = colors.panel
      ctx.globalAlpha = 0.85
      ctx.fillRect(sx - 3, sy - 9, tw + 6, 18)
      ctx.globalAlpha = 1
      ctx.fillStyle = p.key === focus ? colors.ink : colors.ink2
      ctx.fillText(text, sx, sy)
    }
  }, [layout, visibleEdges, neighbors, selected, hover, colors, clusterLabels])

  const schedule = React.useCallback(() => {
    cancelAnimationFrame(frame.current)
    frame.current = requestAnimationFrame(draw)
  }, [draw])
  React.useEffect(schedule, [schedule])

  const doFit = React.useCallback(() => {
    const { w, h } = size.current
    if (!w || !h) return
    view.current = fitView(layout.bounds, w, h)
    schedule()
  }, [layout, schedule])

  // 크기 · devicePixelRatio
  React.useEffect(() => {
    const el = wrap.current
    const cv = canvas.current
    if (!el || !cv) return
    const ro = new ResizeObserver(() => {
      const r = el.getBoundingClientRect()
      if (!r.width || !r.height) return
      const dpr = window.devicePixelRatio || 1
      size.current = { w: r.width, h: r.height }
      cv.width = Math.round(r.width * dpr)
      cv.height = Math.round(r.height * dpr)
      cv.style.width = `${r.width}px`
      cv.style.height = `${r.height}px`
      if (!fitted.current) {
        fitted.current = true
        view.current = fitView(layout.bounds, r.width, r.height)
      }
      schedule()
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [layout, schedule])

  // 자료가 바뀌면 다시 맞춘다
  React.useEffect(() => {
    fitted.current = false
    doFit()
    if (size.current.w) fitted.current = true
  }, [layout, doFit])

  const animateTo = React.useCallback(
    (to: View) => {
      const from = { ...view.current }
      const t0 = performance.now()
      const step = (now: number) => {
        const p = Math.min(1, (now - t0) / 280)
        const e = 1 - (1 - p) ** 3
        view.current = { x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e, k: from.k + (to.k - from.k) * e }
        draw()
        if (p < 1) requestAnimationFrame(step)
      }
      requestAnimationFrame(step)
    },
    [draw],
  )

  React.useImperativeHandle(
    apiRef,
    () => ({
      fit: () => {
        const { w, h } = size.current
        animateTo(fitView(layout.bounds, w, h))
      },
      zoom: (f) => {
        const { w, h } = size.current
        const v = view.current
        const k = Math.max(0.15, Math.min(8, v.k * f))
        animateTo({ k, x: w / 2 - ((w / 2 - v.x) / v.k) * k, y: h / 2 - ((h / 2 - v.y) / v.k) * k })
      },
      flyTo: (x, y, r) => {
        const { w, h } = size.current
        animateTo(fitView({ minX: x - r, maxX: x + r, minY: y - r, maxY: y + r }, w, h, 60))
      },
    }),
    [animateTo, layout],
  )

  const toWorld = (cx: number, cy: number) => {
    const v = view.current
    return { x: (cx - v.x) / v.k, y: (cy - v.y) / v.k }
  }
  const hit = (cx: number, cy: number): string | null => {
    const p = toWorld(cx, cy)
    let best: string | null = null
    let bd = Infinity
    const slack = 4 / view.current.k
    for (const n of layout.nodes) {
      const d = Math.hypot(n.x - p.x, n.y - p.y)
      if (d < n.r + slack && d < bd) {
        bd = d
        best = n.key
      }
    }
    return best
  }

  const drag = React.useRef<{ x: number; y: number; vx: number; vy: number; moved: boolean } | null>(null)
  const local = (e: React.PointerEvent | React.WheelEvent) => {
    const r = canvas.current!.getBoundingClientRect()
    return { x: e.clientX - r.left, y: e.clientY - r.top }
  }

  return (
    <div ref={wrap} className="absolute inset-0 overflow-hidden">
      <canvas
        ref={canvas}
        role="img"
        aria-label={label}
        data-testid="graph-canvas"
        className={hover ? 'cursor-pointer' : 'cursor-grab active:cursor-grabbing'}
        onPointerDown={(e) => {
          const p = local(e)
          drag.current = { x: p.x, y: p.y, vx: view.current.x, vy: view.current.y, moved: false }
          canvas.current?.setPointerCapture(e.pointerId)
        }}
        onPointerMove={(e) => {
          const p = local(e)
          const d = drag.current
          if (d) {
            if (Math.abs(p.x - d.x) + Math.abs(p.y - d.y) > 3) d.moved = true
            if (d.moved) {
              view.current = { ...view.current, x: d.vx + p.x - d.x, y: d.vy + p.y - d.y }
              schedule()
            }
            return
          }
          const k = hit(p.x, p.y)
          if (k !== hover) setHover(k)
        }}
        onPointerUp={(e) => {
          const d = drag.current
          drag.current = null
          if (d && !d.moved) {
            const p = local(e)
            onSelect(hit(p.x, p.y))
          }
        }}
        onPointerLeave={() => setHover(null)}
        onWheel={(e) => {
          const p = local(e)
          const v = view.current
          const k = Math.max(0.15, Math.min(8, v.k * Math.exp(-e.deltaY * 0.0015)))
          view.current = { k, x: p.x - ((p.x - v.x) / v.k) * k, y: p.y - ((p.y - v.y) / v.k) * k }
          schedule()
        }}
      />
    </div>
  )
}
