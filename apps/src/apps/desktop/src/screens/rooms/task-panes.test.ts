import { paneLeaf, paneLeaves, splitPane } from '@tting-task-manager/ui'
import { describe, expect, it } from 'vitest'
import { arrange, isFirst, LIST, localLayouts, openBeside } from './task-panes'

const all = () => true
const ab = splitPane(paneLeaf('run:a'), 'run:a', 'run:b', 'right')

describe('할 일 방의 칸', () => {
  it('주소가 가리키는 Run 은 Run 목록 자리에서, 목록이 없으면 고른 칸에서 열린다', () => {
    expect(arrange(paneLeaf(LIST), 'run:a', null, all)).toEqual(paneLeaf('run:a'))
    expect(paneLeaves(arrange(ab, 'out:x', 'run:b', all))).toEqual(['run:a', 'out:x'])
    expect(arrange(ab, 'run:b', 'run:a', all)).toEqual(ab)
  })
  it('없어진 Run 은 빼고, 남은 것이 없으면 Run 목록이다', () => {
    expect(arrange(ab, null, null, (o) => o !== 'run:a')).toEqual(paneLeaf('run:b'))
    expect(arrange(ab, null, null, () => false)).toEqual(paneLeaf(LIST))
  })
  it('칸은 여는 만큼 늘고, 이미 연 것은 다시 열지 않는다', () => {
    const many = ['run:c', 'run:d', 'out:x', 'out:y', 'out:z'].reduce((t, o) => openBeside(t, 'run:a', o, 'right'), ab)
    expect(paneLeaves(many)).toHaveLength(7)
    expect(openBeside(many, 'run:a', 'run:c', 'right')).toBe(many)
  })
  it('화면에 두던 배치 가운데 읽을 수 있는 것만 서버로 옮긴다', () => {
    const raw = JSON.stringify([['#T1', ab], ['#T2', { split: 'row' }], 'x', [3, ab]])
    expect(localLayouts(raw)).toEqual([['#T1', ab]])
    expect(localLayouts(null)).toEqual([])
    expect(localLayouts('{')).toEqual([])
    expect([isFirst(paneLeaf(LIST)), isFirst(ab)]).toEqual([true, false])
  })
})
