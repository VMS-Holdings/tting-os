import { describe, expect, it } from 'vitest'
import { emptyKind } from './empty'

describe('빈 그래프', () => {
  it('거르기 없이 비어 있으면 개념이 아직 없는 것이다', () => {
    expect(emptyKind({})).toBe('none')
    expect(emptyKind({ types: [] })).toBe('none')
  })
  it('종류나 단계를 걸어 비었으면 거르기 결과가 없는 것이다', () => {
    expect(emptyKind({ types: ['issue'] })).toBe('filtered')
    expect(emptyKind({ tier: 'cold' })).toBe('filtered')
    expect(emptyKind({ types: ['person'], tier: 'hot' })).toBe('filtered')
  })
})
