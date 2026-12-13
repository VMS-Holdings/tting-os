// 결정론적 배치: 군집 안은 해바라기, 군집끼리는 바깥으로 도는 나선에 겹치지 않게
import type { GraphEdge, GraphNode } from '../../api-types'

const GOLDEN = Math.PI * (3 - Math.sqrt(5))
/** 노드 사이 간격 (세계 좌표) */
const STEP = 14

interface Placed {
  key: string
  x: number
  y: number
  r: number
  degree: number
  node: GraphNode
}
interface ClusterCircle {
  id: string
  x: number
  y: number
  r: number
  size: number
}
export interface Layout {
  nodes: Placed[]
  byKey: Map<string, Placed>
  clusters: ClusterCircle[]
  bounds: { minX: number; minY: number; maxX: number; maxY: number }
}

/** 노드 반지름: 연결이 많을수록 조금 크게 */
const nodeRadius = (degree: number) => 2.6 + Math.min(5, Math.sqrt(degree) * 1.1)

export function layoutGraph(nodes: GraphNode[], edges: GraphEdge[]): Layout {
  const degree = new Map<string, number>()
  for (const e of edges) {
    degree.set(e.src, (degree.get(e.src) ?? 0) + 1)
    degree.set(e.dst, (degree.get(e.dst) ?? 0) + 1)
  }
  // 군집 묶기 (군집 없는 개념은 '_' 하나로)
  const groups = new Map<string, GraphNode[]>()
  for (const n of nodes) {
    const c = n.cluster ?? '_'
    const g = groups.get(c)
    if (g) g.push(n)
    else groups.set(c, [n])
  }
  const order = [...groups.entries()].sort((a, b) => b[1].length - a[1].length || a[0].localeCompare(b[0]))

  const placedCircles: ClusterCircle[] = []
  const out: Placed[] = []
  const PAD = STEP * 2.2
  for (const [id, list] of order) {
    const r = STEP * Math.sqrt(list.length + 0.5) + STEP
    // 나선을 따라 바깥으로 걸으며 처음 겹치지 않는 자리
    let cx = 0
    let cy = 0
    if (placedCircles.length) {
      for (let i = 1; i < 4000; i++) {
        const rr = STEP * 1.6 * Math.sqrt(i)
        const x = rr * Math.cos(i * GOLDEN)
        const y = rr * Math.sin(i * GOLDEN)
        if (placedCircles.every((c) => Math.hypot(c.x - x, c.y - y) >= c.r + r + PAD)) {
          cx = x
          cy = y
          break
        }
      }
    }
    placedCircles.push({ id, x: cx, y: cy, r, size: list.length })
    // 허브(연결 많은 것)가 가운데
    const sorted = [...list].sort((a, b) => (degree.get(b.key) ?? 0) - (degree.get(a.key) ?? 0) || a.key.localeCompare(b.key))
    sorted.forEach((n, i) => {
      const rr = STEP * Math.sqrt(i + 0.5)
      const d = degree.get(n.key) ?? 0
      out.push({ key: n.key, x: cx + rr * Math.cos(i * GOLDEN), y: cy + rr * Math.sin(i * GOLDEN), r: nodeRadius(d), degree: d, node: n })
    })
  }
  const bounds = { minX: 0, minY: 0, maxX: 0, maxY: 0 }
  for (const c of placedCircles) {
    bounds.minX = Math.min(bounds.minX, c.x - c.r)
    bounds.minY = Math.min(bounds.minY, c.y - c.r)
    bounds.maxX = Math.max(bounds.maxX, c.x + c.r)
    bounds.maxY = Math.max(bounds.maxY, c.y + c.r)
  }
  return { nodes: out, byKey: new Map(out.map((p) => [p.key, p])), clusters: placedCircles, bounds }
}

/** 두 점 사이 곡선 Bézier 의 조절점 (선 방향의 왼쪽으로 휘게) */
export function curveControl(ax: number, ay: number, bx: number, by: number, bend = 0.18): [number, number] {
  const mx = (ax + bx) / 2
  const my = (ay + by) / 2
  return [mx - (by - ay) * bend, my + (bx - ax) * bend]
}

/** 화면 크기에 맞는 보기 (k: 배율, x/y: 화면 이동) */
export function fitView(b: Layout['bounds'], w: number, h: number, pad = 40): { x: number; y: number; k: number } {
  const bw = Math.max(1, b.maxX - b.minX)
  const bh = Math.max(1, b.maxY - b.minY)
  const k = Math.max(0.2, Math.min(4, Math.min((w - pad * 2) / bw, (h - pad * 2) / bh)))
  return { k, x: w / 2 - ((b.minX + b.maxX) / 2) * k, y: h / 2 - ((b.minY + b.maxY) / 2) * k }
}
