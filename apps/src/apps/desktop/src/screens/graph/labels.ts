// 캔버스 이름표 고르기 (문구 · 그리기 없는 순수 함수). 엔티티가 먼저 읽히고 폴더 이름표는 줄인다
import { isEntityType } from './kinds'

export const NEAR_ZOOM = 1.6
export const ENTITY_LABELS_FAR = 40
export const NODE_MIN_DEGREE_FAR = 6
export const NODE_MIN_DEGREE_NEAR = 2
export const CLUSTER_MIN_SCREEN_PX = 26
export const CLUSTER_LABELS_FAR = 12

interface LabelNode {
  key: string
  degree: number
  node: { type: string }
}

/** 이름표를 달 노드를 먼저 그릴 차례로. 겹치면 앞의 것이 남는다: 가리킨 것 → 고른 것 → 엔티티 → 선이 많은 것 */
export function nodeLabelOrder<T extends LabelNode>(nodes: T[], o: { focus: string | null; ego: Set<string> | null; selected: string | null; zoom: number }): T[] {
  const rank = (p: T) => (p.key === o.focus ? 0 : p.key === o.selected ? 1 : isEntityType(p.node.type) ? 2 : 3)
  const order = (a: T, b: T) => rank(a) - rank(b) || b.degree - a.degree || a.key.localeCompare(b.key)
  if (o.focus) return nodes.filter((p) => p.key === o.focus || o.ego?.has(p.key)).sort(order)
  const near = o.zoom > NEAR_ZOOM
  const entities = nodes.filter((p) => isEntityType(p.node.type) && p.key !== o.selected).sort(order)
  const shownEntities = near ? entities : entities.filter((p) => p.degree > 0).slice(0, ENTITY_LABELS_FAR)
  const min = near ? NODE_MIN_DEGREE_NEAR : NODE_MIN_DEGREE_FAR
  const rest = nodes.filter((p) => p.key === o.selected || (!isEntityType(p.node.type) && p.degree >= min))
  return [...shownEntities, ...rest].sort(order)
}

/** 이름표를 달 폴더(군집). 화면에서 충분히 큰 것만, 멀리서는 큰 것 몇 개만. 가리킨 노드의 폴더는 늘 단다 */
export function clusterLabelIds(clusters: { id: string; r: number; size: number }[], zoom: number, focusCluster: string | null): Set<string> {
  const big = clusters.filter((c) => c.r * zoom >= CLUSTER_MIN_SCREEN_PX).sort((a, b) => b.size - a.size || a.id.localeCompare(b.id))
  const shown = zoom > NEAR_ZOOM ? big : big.slice(0, CLUSTER_LABELS_FAR)
  const ids = new Set(shown.map((c) => c.id))
  if (focusCluster) ids.add(focusCluster)
  return ids
}
