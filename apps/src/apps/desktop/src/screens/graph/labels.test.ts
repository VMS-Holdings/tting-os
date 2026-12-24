import { describe, expect, it } from 'vitest'
import { CLUSTER_LABELS_FAR, clusterLabelIds, ENTITY_LABELS_FAR, nodeLabelOrder } from './labels'

const n = (key: string, type: string, degree: number) => ({ key, degree, node: { type } })
const keys = (list: { key: string }[]) => list.map((p) => p.key)

describe('캔버스 이름표', () => {
  const nodes = [n('rule-a', 'rule', 9), n('fact-b', 'fact', 3), n('exporter', 'system', 2), n('ads', 'project', 7), n('alone', 'dataset', 0), n('fact-c', 'fact', 1)]

  it('멀리서는 선이 있는 엔티티가 먼저, 그 뒤에 선이 많은 지식만', () => {
    expect(keys(nodeLabelOrder(nodes, { focus: null, ego: null, selected: null, zoom: 1 }))).toEqual(['ads', 'exporter', 'rule-a'])
  })
  it('가까이서는 선이 없는 엔티티와 선이 둘 이상인 지식도 단다', () => {
    expect(keys(nodeLabelOrder(nodes, { focus: null, ego: null, selected: null, zoom: 2 }))).toEqual(['ads', 'exporter', 'alone', 'rule-a', 'fact-b'])
  })
  it('고른 것은 늘 달고 엔티티보다 앞선다', () => {
    expect(keys(nodeLabelOrder(nodes, { focus: null, ego: null, selected: 'fact-c', zoom: 1 }))).toEqual(['fact-c', 'ads', 'exporter', 'rule-a'])
  })
  it('가리키면 그것과 이웃만: 가리킨 것 → 엔티티 이웃 → 나머지 이웃', () => {
    const ego = new Set(['rule-a', 'exporter', 'fact-c'])
    expect(keys(nodeLabelOrder(nodes, { focus: 'fact-b', ego, selected: null, zoom: 1 }))).toEqual(['fact-b', 'exporter', 'rule-a', 'fact-c'])
  })
  it('멀리서 다는 엔티티 수에 위 끝이 있다', () => {
    const many = Array.from({ length: ENTITY_LABELS_FAR + 15 }, (_, i) => n(`e${String(i).padStart(3, '0')}`, 'system', 100 - i))
    const got = nodeLabelOrder(many, { focus: null, ego: null, selected: null, zoom: 0.3 })
    expect(got).toHaveLength(ENTITY_LABELS_FAR)
    expect(got[0]!.key).toBe('e000')
  })

  it('폴더 이름표는 화면에서 충분히 큰 것만, 멀리서는 큰 것 몇 개만 단다', () => {
    const small = Array.from({ length: 300 }, (_, i) => ({ id: `one-${i}`, r: 31, size: 1 }))
    const large = Array.from({ length: 20 }, (_, i) => ({ id: `big-${String(i).padStart(2, '0')}`, r: 120, size: 60 - i }))
    const far = clusterLabelIds([...small, ...large], 0.25, null)
    expect(far.size).toBe(CLUSTER_LABELS_FAR)
    expect(far.has('big-00') && !far.has('big-12') && !far.has('one-0')).toBe(true)
    expect(clusterLabelIds([...small, ...large], 0.25, 'one-7').has('one-7')).toBe(true)
    expect(clusterLabelIds([...small, ...large], 2, null).size).toBe(320)
    expect(clusterLabelIds(small, 0.5, null).size).toBe(0)
  })
})
