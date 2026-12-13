import { describe, expect, it } from 'vitest'
import type { GraphEdge, GraphNode } from '../../api-types'
import { layoutGraph } from './layout'

const make = (n: number, clusters: number) => {
  const nodes: GraphNode[] = Array.from({ length: n }, (_, i) => ({ key: `k${i}`, type: 'system', title: `n${i}`, cluster: `c${i % clusters}`, tier: 'hot' }))
  const edges: GraphEdge[] = nodes.slice(1).map((x, i) => ({ src: x.key, dst: nodes[i % clusters]!.key, kind: 'rel', rel: null, inferred: false }))
  return { nodes, edges }
}

describe('layoutGraph', () => {
  it('같은 자료면 같은 자리 (결정론)', () => {
    const { nodes, edges } = make(90, 8)
    const a = layoutGraph(nodes, edges)
    const b = layoutGraph([...nodes].reverse(), edges)
    for (const p of a.nodes) {
      const q = b.byKey.get(p.key)!
      expect(Math.round(q.x * 1000)).toBe(Math.round(p.x * 1000))
      expect(Math.round(q.y * 1000)).toBe(Math.round(p.y * 1000))
    }
  })
  it('군집 원이 겹치지 않는다', () => {
    const { nodes, edges } = make(200, 12)
    const { clusters } = layoutGraph(nodes, edges)
    for (let i = 0; i < clusters.length; i++)
      for (let j = i + 1; j < clusters.length; j++) {
        const a = clusters[i]!
        const b = clusters[j]!
        expect(Math.hypot(a.x - b.x, a.y - b.y)).toBeGreaterThanOrEqual(a.r + b.r)
      }
  })
  it('2천 개도 모든 노드를 유한한 좌표에 놓는다', () => {
    const { nodes, edges } = make(2000, 40)
    const l = layoutGraph(nodes, edges)
    expect(l.nodes).toHaveLength(2000)
    expect(l.clusters).toHaveLength(40)
    for (const p of l.nodes) expect(Number.isFinite(p.x) && Number.isFinite(p.y)).toBe(true)
  })
})
