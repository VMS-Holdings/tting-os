import { describe, expect, it } from 'vitest'
import { clampSize, findSpot, hit, moved, settle, type Placed } from './grid'

const d = { cols: 6, rows: 4 }

describe('grid', () => {
  it('맞닿은 칸은 겹친 것이 아니다', () => {
    expect(hit({ x: 0, y: 0, w: 2, h: 1 }, { x: 2, y: 0, w: 2, h: 1 })).toBe(false)
    expect(hit({ x: 0, y: 0, w: 2, h: 1 }, { x: 1, y: 0, w: 2, h: 1 })).toBe(true)
  })

  it('빈 자리는 오른쪽 열 위부터 찾는다', () => {
    expect(findSpot({ w: 2, h: 1 }, [], d)).toEqual({ x: 4, y: 0 })
    expect(findSpot({ w: 2, h: 1 }, [{ x: 4, y: 0, w: 2, h: 1 }], d)).toEqual({ x: 4, y: 1 })
  })

  it('near 가 있으면 가까운 빈 칸을 고른다', () => {
    expect(findSpot({ w: 1, h: 1 }, [{ x: 0, y: 0, w: 1, h: 1 }], d, { x: 0, y: 0 })).toEqual({ x: 1, y: 0 })
  })

  it('크기는 격자와 최대 크기를 넘지 않는다', () => {
    expect(clampSize(9, 9, d)).toEqual({ w: 4, h: 3 })
    expect(clampSize(0, 0, d)).toEqual({ w: 1, h: 1 })
    expect(clampSize(4, 3, { cols: 2, rows: 2 })).toEqual({ w: 2, h: 2 })
  })

  it('앞에 있는 위젯이 자리를 지키고 겹친 위젯이 비켜난다', () => {
    const items: Placed[] = [
      { id: 'a', x: 0, y: 0, w: 2, h: 2 },
      { id: 'b', x: 1, y: 1, w: 2, h: 1 },
    ]
    const out = settle(items, d)
    expect(out[0]).toEqual(items[0])
    expect(hit(out[0]!, out[1]!)).toBe(false)
  })

  it('자리를 정하지 않은 위젯(x < 0)은 빈 칸에 놓는다', () => {
    const out = settle([{ id: 'a', x: -1, y: -1, w: 2, h: 1 }], d)
    expect(out).toEqual([{ id: 'a', x: 4, y: 0, w: 2, h: 1 }])
  })

  it('자리가 없으면 한 칸으로 줄이고, 그래도 없으면 뺀다', () => {
    const tiny = { cols: 2, rows: 1 }
    const out = settle(
      [
        { id: 'a', x: 0, y: 0, w: 1, h: 1 },
        { id: 'b', x: 0, y: 0, w: 2, h: 1 },
        { id: 'c', x: 0, y: 0, w: 1, h: 1 },
      ],
      tiny,
    )
    expect(out.map((o) => [o.id, o.w])).toEqual([
      ['a', 1],
      ['b', 1],
    ])
  })

  it('옮긴 위젯이 먼저 놓이고, 빠진 위젯은 저장된 값을 잃지 않는다', () => {
    const tiny = { cols: 2, rows: 1 }
    const items: Placed[] = [
      { id: 'a', x: 0, y: 0, w: 1, h: 1 },
      { id: 'b', x: 1, y: 0, w: 1, h: 1 },
      { id: 'c', x: 5, y: 3, w: 2, h: 2 },
    ]
    const out = moved(items, { id: 'b', x: 0, y: 0, w: 1, h: 1 }, tiny)
    expect(out.find((o) => o.id === 'b')).toMatchObject({ x: 0, y: 0 })
    expect(out.find((o) => o.id === 'a')).toMatchObject({ x: 1, y: 0 })
    expect(out.find((o) => o.id === 'c')).toEqual(items[2])
  })
})
