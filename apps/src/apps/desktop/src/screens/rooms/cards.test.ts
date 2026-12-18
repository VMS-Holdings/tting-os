import { describe, expect, it } from 'vitest'
import type { Message, Preview } from '../../api-types'
import { type Block, cardSlots } from './blocks'

const m = (seq: number, role: string): Message => ({ session_id: 'S', seq, role, text: '', meta: {}, at: '' })
const p = (id: string, seq: number | null) => ({ id, seq }) as Preview

describe('결과물 카드 자리', () => {
  const blocks: Block[] = [
    { kind: 'msg', m: m(1, 'user') },
    { kind: 'msg', m: m(2, 'assistant') },
    { kind: 'steps', items: [m(3, 'tool'), m(4, 'tool')] },
    { kind: 'msg', m: m(5, 'assistant') },
    { kind: 'steps', items: [m(6, 'tool')] },
  ]
  it('쓴 단계 뒤 첫 답 아래', () => {
    expect(cardSlots(blocks, [p('a', 3)]).get(3)?.map((x) => x.id)).toEqual(['a'])
  })
  it('뒤에 답이 없으면 그 단계 묶음 아래, 순번을 모르면 맨 끝', () => {
    const slots = cardSlots(blocks, [p('b', 6), p('c', null)])
    expect(slots.get(4)?.map((x) => x.id)).toEqual(['b', 'c'])
  })
})
