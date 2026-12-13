import { describe, expect, it } from 'vitest'
import { placeCard } from '../src/components/spotlight'

describe('Spotlight 카드 자리', () => {
  const vw = 1360
  const vh = 880
  it('대상 아래가 먼저', () => {
    const p = placeCard({ x: 10, y: 50, w: 200, h: 30 }, vw, vh, 160)
    expect(p.top).toBeGreaterThan(80)
    expect(p.left).toBe(12)
  })
  it('아래 자리가 없으면 위', () => {
    const p = placeCard({ x: 400, y: 780, w: 500, h: 60 }, vw, vh, 160)
    expect(p.top + 160).toBeLessThanOrEqual(780)
  })
  it('대상이 화면 높이를 다 쓰면 오른쪽', () => {
    const p = placeCard({ x: 0, y: 0, w: 216, h: 880 }, vw, vh, 160)
    expect(p.left).toBeGreaterThan(216)
  })
  it('대상이 없으면 가운데, 화면 밖으로 나가지 않는다', () => {
    const p = placeCard(null, vw, vh, 160)
    expect(p.left).toBe((vw - 320) / 2)
    const q = placeCard({ x: 1300, y: 10, w: 50, h: 20 }, vw, vh, 160)
    expect(q.left + 320).toBeLessThanOrEqual(vw)
  })
})
