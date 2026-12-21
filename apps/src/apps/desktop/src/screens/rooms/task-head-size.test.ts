import { describe, expect, it } from 'vitest'
import { CHAT_MIN, HEAD_MAX, HEAD_MIN, headHeight } from './task-head-size'

const CONTENT = { short: 150, mid: 300, long: 4000 }
const ROOM = { tiny: 260, normal: 800, tall: 1600 }
const CHOSEN = { none: null, small: 40, huge: 3000 }

describe('할 일 칸의 높이', () => {
  // 바뀌는 것(글 · 방 · 정한 크기)의 짝 조합
  it.each([
    ['short', 'tiny', 'none', 130],
    ['short', 'normal', 'small', HEAD_MIN],
    ['short', 'tall', 'huge', 1400],
    ['mid', 'tiny', 'small', HEAD_MIN],
    ['mid', 'normal', 'none', 300],
    ['mid', 'tall', 'none', 300],
    ['long', 'tiny', 'huge', HEAD_MIN],
    ['long', 'normal', 'none', HEAD_MAX],
    ['long', 'tall', 'small', HEAD_MIN],
    ['mid', 'normal', 'huge', 600],
  ] as const)('%s 글 · %s 방 · 정한 크기 %s → %dpx', (c, r, p, want) => {
    expect(headHeight({ content: CONTENT[c], room: ROOM[r], chosen: CHOSEN[p] })).toBe(want)
  })

  it('어떤 값에서도: 최소보다 작지 않고, 정한 크기가 없으면 최대를 넘지 않고, 방이 넉넉하면 대화 자리를 남기고, 다시 넣어도 그대로다', () => {
    for (let content = 0; content < 1500; content += 37)
      for (let room = 0; room < 1700; room += 53)
        for (const chosen of [null, 0, 113, 400, 2000]) {
          const h = headHeight({ content, room, chosen })
          expect(h).toBeGreaterThanOrEqual(HEAD_MIN)
          if (chosen === null) expect(h).toBeLessThanOrEqual(HEAD_MAX)
          if (room >= HEAD_MIN + CHAT_MIN && (chosen !== null || room >= CHAT_MIN * 2)) expect(room - h).toBeGreaterThanOrEqual(CHAT_MIN)
          // 글이 길어진다고 줄지 않는다
          expect(headHeight({ content: content + 50, room, chosen })).toBeGreaterThanOrEqual(h)
          expect(headHeight({ content, room, chosen: chosen === null ? null : h })).toBe(h)
        }
  })
})
