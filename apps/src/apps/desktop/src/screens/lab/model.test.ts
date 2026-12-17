import { describe, expect, it } from 'vitest'
import { at, floorOf, turnScores } from './model'

const run = (c: string, turn: number, score: number | null) => ({ case: c, turn, score })

describe('프롬프트/스킬 테스트의 점 그림', () => {
  it('한 번에 푼 문제들의 평균을 번마다 낸다', () => {
    expect(turnScores({ runs: [run('a', 0, 80), run('b', 0, 91), run('a', 1, 70), run('b', 1, 70)] })).toEqual([86, 70])
  })

  it('채점하지 못한 답이 있는 번은 뺀다', () => {
    expect(turnScores({ runs: [run('a', 0, 80), run('b', 0, null), run('a', 2, 60)] })).toEqual([60])
  })

  it('눈금은 목표와 모든 점을 담고 0 아래로 내려가지 않는다', () => {
    const cell = (score: number) => ({ candidate: 'c', model: 'm', score, runs: [run('a', 0, score)] })
    expect(floorOf({ target: 90, cells: [cell(83)] })).toBe(70)
    expect(floorOf({ target: 5, cells: [cell(40)] })).toBe(0)
    expect([at(70, 70), at(85, 70), at(100, 70), at(10, 70)]).toEqual([0, 50, 100, 0])
  })
})
