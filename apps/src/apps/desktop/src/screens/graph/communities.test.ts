import { describe, expect, it } from 'vitest'
import type { GraphResult, KnowledgeHealth } from '../../api-types'
import { clusterSummary, communitiesOf, communityOfNode, proposalsCount } from './communities'

const g = {
  nodes: [
    { key: 'a', type: 'decision', title: 'A', cluster: 'w/k/x', tier: 'hot', community: 'c1' },
    { key: 'b', type: 'fact', title: 'B', cluster: 'w/k/x', tier: 'hot', community: null },
  ],
  edges: [],
  clusters: [{ id: 'w/k/x', label: 'x', size: 2, summary: '검색 범위 결정 묶음' }],
  communities: [
    { id: 'c2', key: 'k2', label: '작은 묶음', summary: null, size: 3 },
    { id: 'c1', key: 'k1', label: '검색', summary: '검색 범위 결정 묶음', size: 4 },
    { id: '', key: 'bad', label: 'x', summary: null, size: 9 },
  ],
  hubs: [],
} as unknown as GraphResult

describe('communities', () => {
  it('큰 것부터 · 빈 id 는 뺀다', () => {
    expect(communitiesOf(g).map((c) => c.id)).toEqual(['c1', 'c2'])
    expect(communitiesOf(undefined)).toEqual([])
  })
  it('노드 → 커뮤니티 · 클러스터 요약', () => {
    expect(communityOfNode(g, 'a')?.summary).toBe('검색 범위 결정 묶음')
    expect(communityOfNode(g, 'b')).toBeNull()
    expect(clusterSummary(g.clusters[0]!)).toBe('검색 범위 결정 묶음')
  })
  it('진화 제안 수', () => {
    expect(proposalsCount({ evolution: { count: 3 } } as unknown as KnowledgeHealth)).toBe(3)
    expect(proposalsCount(undefined)).toBe(0)
  })
})
