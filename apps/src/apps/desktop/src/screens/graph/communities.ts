// GraphRAG 커뮤니티 요약 — knowledge.graph 의 communities · clusters.summary · nodes.community · knowledge.health.evolution
import type { GraphCluster, GraphResult, KnowledgeHealth } from '../../api-types'

export interface CommunityInfo {
  id: string
  /** 요약 문서 노드 키 (검사 칸으로 열기) */
  key: string
  label: string
  summary: string | null
  size: number
}

const str = (v: string | null | undefined) => (v && v.trim() ? v : null)

/** 커뮤니티 목록 (큰 것부터) */
export function communitiesOf(g: GraphResult | undefined): CommunityInfo[] {
  return (g?.communities ?? [])
    .map((c) => ({ id: c.id, key: c.key, label: str(c.label) ?? c.id, summary: str(c.summary), size: c.size ?? 0 }))
    .filter((c) => c.id && c.key)
    .sort((a, b) => b.size - a.size || a.label.localeCompare(b.label))
}

/** 토픽(경로 클러스터) 줄에 붙일 커뮤니티 요약 */
export function clusterSummary(c: GraphCluster): string | null {
  return str(c.summary)
}

/** 노드가 속한 커뮤니티 */
export function communityOfNode(g: GraphResult | undefined, key: string): CommunityInfo | null {
  const id = str(g?.nodes.find((x) => x.key === key)?.community)
  if (!id) return null
  return communitiesOf(g).find((c) => c.id === id) ?? null
}

/** 주간 진화 제안 수 */
export function proposalsCount(h: KnowledgeHealth | undefined): number {
  return h?.evolution?.count ?? 0
}
