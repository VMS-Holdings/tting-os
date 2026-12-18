import { describe, expect, it } from 'vitest'
import type { ReceivedItem } from '../api-types'
import { receivedGroups } from './received-data'

const got = (id: string, verdict: ReceivedItem['verdict']) => ({ id, verdict })
const shape = (items: { id: string; verdict: ReceivedItem['verdict'] }[]) => receivedGroups(items).map((g) => [g.key, g.items.map((r) => r.id)])

describe('받은 것 묶기', () => {
  it('확인할 것은 내가 정해야 하는 것만 센다 — 이미 할 일로 들어간 것은 정해진 것에 든다', () => {
    // 이슈 190: 단추는 「확인할 것 2개」인데 목록은 4건
    const groups = receivedGroups([got('a', 'unsure'), got('b', 'unsure'), got('c', 'task'), got('d', 'task')])
    expect(groups.map((g) => [g.key, g.items.length])).toEqual([
      ['unsure', 2],
      ['settled', 2],
    ])
  })
  it('확인할 것 → 판정 전 → 정해진 것 순서로, 묶음 안은 받은 순서 그대로', () => {
    expect(shape([got('a', 'unsure'), got('b', 'task'), got('c', 'pending'), got('d', 'not_task'), got('e', 'pending')])).toEqual([
      ['unsure', ['a']],
      ['pending', ['c', 'e']],
      ['settled', ['b', 'd']],
    ])
  })
  it('빈 묶음은 내지 않는다', () => {
    expect(shape([got('a', 'not_task'), got('b', 'task')])).toEqual([['settled', ['a', 'b']]])
    expect(shape([])).toEqual([])
  })
})
