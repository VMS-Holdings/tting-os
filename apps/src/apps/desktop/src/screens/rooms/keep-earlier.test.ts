import { describe, expect, it } from 'vitest'
import type { Message } from '../../api-types'
import { keepEarlier, linesToAsk } from './keep-earlier'

const row = (seq: number, session = 'S', done = true): Message => ({ session_id: session, seq, role: seq % 5 ? 'tool' : 'assistant', text: `Bash: ${seq}`, meta: { tool: { id: `t${seq}`, name: 'Bash', done } }, at: '2026-12-21T09:00:00Z' })
const rows = (from: number, to: number, session = 'S', done = true) => Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => row(from + i, session, done))
const seqs = (m: Message[]) => m.map((x) => x.seq)

/** 서버: 줄 `last` 까지 있을 때 최근 `n` 줄 */
const recent = (last: number, n = 200) => rows(Math.max(1, last - n + 1), last)

describe('받아 둔 앞줄 지키기', () => {
  // pairwise: 받아 둔 것 × 새로 받은 것
  const got = { empty: [], few: rows(301, 305), window: rows(301, 500) }
  const had = {
    none: [],
    'other-session': rows(101, 300, 'other'),
    'before-with-hole': rows(1, 299),
    'before-adjacent': rows(101, 300),
    overlap: rows(201, 303),
    'longer-than-cap': rows(1, 300).map((m) => ({ ...m, seq: m.seq - 1000 })).concat(rows(-699, 300)).slice(-1000),
  }
  const first: Record<keyof typeof had, number> = { none: 301, 'other-session': 301, 'before-with-hole': 301, 'before-adjacent': 101, overlap: 201, 'longer-than-cap': 0 }
  for (const h of Object.keys(had) as (keyof typeof had)[])
    for (const g of Object.keys(got) as (keyof typeof got)[])
      it(`${h} + ${g}`, () => {
        const out = keepEarlier(had[h], got[g])
        if (g === 'empty') return expect(out).toEqual([])
        const last = got[g].at(-1)!.seq
        expect(out.at(-1)!.seq).toBe(last)
        expect(out[0]!.seq).toBe(h === 'longer-than-cap' ? last - 999 : first[h])
      })

  it('겹치는 줄은 새로 받은 것을 쓴다', () => {
    const out = keepEarlier(rows(1, 10, 'S', false), rows(6, 12))
    expect(out.map((m) => (m.meta.tool as { done: boolean }).done)).toEqual([...Array(5).fill(false), ...Array(7).fill(true)])
  })

  // 속성: 아무렇게나 이어지는 대화를 받아도 지켜지는 것 (씨앗을 정해 언제나 같은 순서)
  let s = 7
  const rand = (n: number) => (s = (s * 1103515245 + 12345) % 2147483648) % n
  it('불변 · 왕복 · 멱등', () => {
    for (let round = 0; round < 200; round++) {
      let last = 1 + rand(400)
      let seen = recent(last)
      const start = seen[0]!.seq
      for (let step = 0; step < 12; step++) {
        last += rand(30)
        const page = recent(last)
        const next = keepEarlier(seen, page)
        // 불변: 빈틈 없이 순서대로이고, 보던 앞줄은 한도 안에서 빠지지 않는다
        expect(seqs(next)).toEqual(Array.from({ length: next.length }, (_, i) => last - next.length + 1 + i))
        expect(next[0]!.seq).toBe(Math.max(start, last - 999))
        // 왕복: 끝에서 받은 만큼 떼면 서버가 준 그대로다
        expect(next.slice(-page.length)).toEqual(page)
        // 멱등: 같은 것을 다시 받아도 그대로다
        expect(keepEarlier(next, page)).toEqual(next)
        seen = next
      }
    }
  })
})

describe('다음에 달라고 할 줄 수', () => {
  it('모두 끝났으면 서버가 정한 만큼', () => {
    expect(linesToAsk([])).toBeUndefined()
    expect(linesToAsk(rows(1, 900))).toBeUndefined()
  })
  it('지금 도는 단계가 끝 쪽이면 그대로다', () => {
    expect(linesToAsk([...rows(1, 299), row(301, 'S', false)])).toBeUndefined()
  })
  it('앞에 끝나지 않은 단계가 있으면 거기까지 덮고, 한도를 넘지 않는다', () => {
    for (const n of [150, 200, 201, 420, 899, 1000]) {
      const asked = linesToAsk([row(1, 'S', false), ...rows(2, n)]) ?? 200
      expect(asked).toBeGreaterThanOrEqual(n)
      expect(asked).toBeLessThanOrEqual(1000)
    }
  })
  it('백 줄이 늘 동안 많아야 한 번 바뀐다', () => {
    const asked = Array.from({ length: 100 }, (_, i) => linesToAsk([row(1, 'S', false), ...rows(2, 450 + i)]))
    expect(new Set(asked).size).toBeLessThanOrEqual(2)
  })
  it('뒤에서 도는 Agent 도 끝나지 않은 것이다', () => {
    const agent = { ...row(1), meta: { tool: { id: 'a', name: 'Agent', done: true, background: true } } }
    expect(linesToAsk([agent, ...rows(2, 400)])).toBe(500)
  })
})
