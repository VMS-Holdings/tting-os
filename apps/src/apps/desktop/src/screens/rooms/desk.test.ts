// @vitest-environment jsdom
import { paneLeaf, paneLeaves, splitPane } from '@tting-task-manager/ui'
import { describe, expect, it } from 'vitest'
import type { ChatFile, Message, Session } from '../../api-types'
import { delegatedBy } from './DelegateCard'
import { resolve } from './desk'
import { stamp, touched } from './FilesPane'

const all = () => true
const ab = splitPane(splitPane(paneLeaf('chat:a'), 'chat:a', 'chat:b', 'right'), 'chat:b', 'files:a', 'bottom')

describe('일반 대화의 칸', () => {
  it('처음 여는 주제는 고른 대화 하나다', () => {
    expect(resolve(null, 'a', undefined, all)).toEqual(paneLeaf('chat:a'))
  })
  it('열린 대화를 고르면 배치가 그대로고, 없는 대화는 마지막에 고른 칸에서 열린다', () => {
    expect(resolve(ab, 'b', undefined, all)).toBe(ab)
    expect(paneLeaves(resolve(ab, 'c', 'chat:b', all))).toEqual(['chat:a', 'chat:c', 'files:a'])
    // 마지막에 고른 칸이 닫혔으면 첫 대화 칸이고, 파일 칸은 갈아 끼우지 않는다
    expect(paneLeaves(resolve(ab, 'c', 'chat:gone', all))).toEqual(['chat:c', 'chat:b', 'files:a'])
    expect(resolve(paneLeaf('files:a'), 'c', undefined, all)).toEqual(paneLeaf('chat:c'))
  })
  it('지웠거나 다른 주제로 옮긴 대화의 칸은 빠진다', () => {
    expect(paneLeaves(resolve(ab, 'a', undefined, (o) => o !== 'chat:b'))).toEqual(['chat:a', 'files:a'])
    expect(resolve(ab, 'a', undefined, () => false)).toEqual(paneLeaf('chat:a'))
  })
})

describe('만든 파일 따라 보기', () => {
  const file = (id: string, mtime: string, writing = false) => ({ id, mtime, writing }) as ChatFile
  it('새로 생겼거나 고쳤거나 고치기 시작한 파일만 고른다', () => {
    const before = new Map([file('x', '1'), file('y', '1')].map((f) => [f.id, stamp(f)]))
    expect(touched(before, [file('x', '1'), file('y', '1')])).toEqual([])
    expect(touched(before, [file('x', '2'), file('y', '1', true), file('z', '1')]).map((f) => f.id)).toEqual(['x', 'y', 'z'])
  })
})

describe('맡긴 일 카드', () => {
  const step = (seq: number, title: string, name = 'mcp__tting-task-manager__delegate', isError = false) =>
    ({ seq, role: 'tool', text: `${name}: x`, meta: { tool: { id: `${seq}`, name, input: { title }, isError } } }) as unknown as Message
  const child = (id: string, title: string) => ({ id, title }) as Session
  const ids = (steps: Message[], kids: Session[]) => [...delegatedBy(steps, kids)].map(([seq, c]) => `${seq}:${c.id}`).sort()
  it('제목으로 찾고, 같은 제목은 만든 차례로 짝짓는다. 실패한 단계는 뺀다', () => {
    const kids = [child('1', 'Prices'), child('2', 'Prices'), child('3', 'Venues')]
    expect(ids([step(1, 'Prices'), step(2, 'Bash', 'Bash'), step(3, 'Prices', undefined, true), step(4, 'Prices')], kids)).toEqual(['1:1', '4:2'])
    // 앞 기록을 덜 읽었으면 남은 단계가 뒤에 만든 대화다
    expect(ids([step(4, 'Prices')], kids)).toEqual(['4:2'])
    expect(ids([step(1, 'Gone')], kids)).toEqual([])
  })
  it('줄인 제목만 앞부분으로 찾는다', () => {
    const kids = [child('1', 'Research pricing'), child('2', 'Research'), child('3', 'A very long ti…')]
    expect(ids([step(1, 'Research pricing'), step(2, 'Research'), step(3, 'A very long title')], kids)).toEqual(['1:1', '2:2', '3:3'])
  })
})
