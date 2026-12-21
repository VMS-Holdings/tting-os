import { paneLeaf, paneLeaves, splitPane } from '@tting-task-manager/ui'
import { describe, expect, it } from 'vitest'
import { arrange, keep, LIST, openBeside } from './task-panes'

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
  it('다섯 번째를 열면 가장 오래 안 본 칸이 닫힌다', () => {
    const four = ['run:c', 'out:x'].reduce((t, o) => openBeside(t, 'run:a', o, 'right', []), ab)
    expect(paneLeaves(four)).toHaveLength(4)
    const next = openBeside(four, 'run:a', 'out:y', 'bottom', ['run:a', 'run:c', 'out:x', 'run:b'])
    expect(paneLeaves(next).sort()).toEqual(['out:x', 'out:y', 'run:a', 'run:c'])
    expect(openBeside(four, 'run:a', 'run:c', 'right', [])).toBe(four)
  })
  it('할 일마다 기억하고, 처음 모양은 기억하지 않는다', () => {
    const one = keep([], '#T1', ab)
    expect(keep(one, '#T2', paneLeaf('run:z')).map(([t]) => t)).toEqual(['#T2', '#T1'])
    expect(keep(one, '#T1', paneLeaf(LIST))).toEqual([])
    const many = Array.from({ length: 60 }, (_, i) => `#T${i}`).reduce<ReturnType<typeof keep>>((k, t) => keep(k, t, ab), [])
    expect(many).toHaveLength(50)
    expect(many[0]![0]).toBe('#T59')
  })
})
