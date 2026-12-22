import { describe, expect, it } from 'vitest'
import type { Preview, PreviewComment } from '../../api-types'
import { makerOf, plainOf, quoteGone, splitByMaker, stateOf, unsentOf } from './outputs'

const p = (id: string, run_id: string | null): Preview => ({
  id,
  task: '#T1',
  run_id,
  session_id: run_id ? null : 'S1',
  path: `/x/${id}.md`,
  name: `${id}.md`,
  kind: 'doc',
  origin: 'found',
  size: 1,
  mtime: null,
  exists: true,
  seq: null,
  created_at: '2026-12-18T00:00:00Z',
  updated_at: '2026-12-18T00:00:00Z',
})
const c = (n: number, preview_id: string, extra: Partial<PreviewComment> = {}): PreviewComment => ({
  id: `c${n}`,
  n,
  preview_id,
  run_id: null,
  anchor: null,
  quote: null,
  body: 'b',
  sent_at: null,
  created_at: '2026-12-18T00:00:00Z',
  ...extra,
})

describe('결과물 코멘트', () => {
  it('상태: 답이 먼저, 그다음 보냄', () => {
    expect(stateOf(c(1, 'a'))).toBe('draft')
    expect(stateOf(c(1, 'a', { sent_at: 'x' }))).toBe('sent')
    expect(stateOf(c(1, 'a', { sent_at: 'x', answer_state: 'addressed' }))).toBe('addressed')
    expect(stateOf(c(1, 'a', { sent_at: 'x', answer_state: 'declined' }))).toBe('declined')
    expect(stateOf(c(1, 'a', { sent_at: 'x' }), new Set([1]))).toBe('addressed')
  })

  it('만든 곳으로 나누면 Run 과 할 일 대화로 갈린다', () => {
    const list = [p('a', 'R1'), p('b', null), p('c', 'R2')]
    const split = splitByMaker([c(1, 'a'), c(2, 'a'), c(3, 'b'), c(4, 'c')], list)
    expect([...split.entries()]).toEqual([
      ['run:R1', 2],
      ['chat', 1],
      ['run:R2', 1],
    ])
    expect(makerOf(list[1])).toBe('chat')
  })

  it('보내기 전만 고른다', () => {
    expect(unsentOf([c(1, 'a'), c(2, 'a', { sent_at: 'x' })]).map((x) => x.n)).toEqual([1])
  })

  it('고쳐서 인용이 사라졌는지', () => {
    const q = c(1, 'a', { quote: 'percentage points' })
    expect(quoteGone(q, plainOf('Use **percentage points** or %?'))).toBe(false)
    expect(quoteGone(q, plainOf('Use pp.'))).toBe(true)
    expect(quoteGone(q, null)).toBe(false)
    // 표의 칸을 넘어 고른 글: 원문에는 칸 사이 공백이 없다
    const cells = c(2, 'a', { quote: 'Winter sale 1,204' })
    expect(quoteGone(cells, 'Campaign' + 'Wintersale' + '1,204')).toBe(false)
    expect(quoteGone(cells, plainOf('| Winter sale | 1,204 |'))).toBe(false)
    expect(quoteGone(cells, plainOf('| Winter sale | 1,310 |'))).toBe(true)
  })
})
