import { describe, expect, it } from 'vitest'
import type { NoteNode } from '../../api-types'
import { ancestors, canDrop, dropAt, findNode, INBOX, insertAt, isPinned, moveTargets, parentPath, rebase, SUMMARY, TRASH } from './tree'

const n = (path: string, children: NoteNode[] = []): NoteNode => ({ path, title: path.split('/').pop()!, icon: null, children })
const TREE = [n('a', [n('a/x', [n('a/x/deep')]), n('a/y')]), n('b'), n('c')]

describe('Note 트리', () => {
  it('경로 계산', () => {
    expect(parentPath('a/x/deep')).toBe('a/x')
    expect(parentPath('a')).toBe('')
    expect(ancestors('a/x/deep')).toEqual(['a', 'a/x'])
    expect(ancestors('a')).toEqual([])
    expect(findNode(TREE, 'a/x/deep')?.title).toBe('deep')
    expect(findNode(TREE, 'zz')).toBeUndefined()
  })
  it('옮길 곳 후보에서 자기와 그 아래를 뺀다', () => {
    expect(moveTargets(TREE, 'a/x').map((t) => [t.path, t.depth])).toEqual([
      ['a', 0],
      ['a/y', 1],
      ['b', 0],
      ['c', 0],
    ])
  })
  it('옮긴 뒤 열린 경로를 따라간다', () => {
    expect(rebase('a/x/deep', 'a/x', 'b/x')).toBe('b/x/deep')
    expect(rebase('a/x', 'a/x', 'b/x')).toBe('b/x')
    expect(rebase('a/xy', 'a/x', 'b/x')).toBe('a/xy')
  })
  it('끌어 놓을 자리', () => {
    expect(dropAt(TREE, 'b', 0.1)).toEqual({ parent: '', before: 'b' })
    expect(dropAt(TREE, 'b', 0.5)).toEqual({ parent: 'b' })
    expect(dropAt(TREE, 'b', 0.9)).toEqual({ parent: '', before: 'c' })
    expect(dropAt(TREE, 'c', 0.9)).toEqual({ parent: '' })
    expect(dropAt(TREE, 'a/x', 0.9)).toEqual({ parent: 'a', before: 'a/y' })
    expect(canDrop('a', { parent: 'a/x' })).toBe(false)
    expect(canDrop('a', { parent: 'a' })).toBe(false)
    expect(canDrop('a/x', { parent: '', before: 'b' })).toBe(true)
  })
  it('그림 줄 넣기', () => {
    expect(insertAt('첫 줄', null, '![](img.png)')).toEqual({ text: '첫 줄\n![](img.png)\n', cursor: 17 })
    expect(insertAt('', null, '![](a.png)')).toEqual({ text: '![](a.png)\n', cursor: 11 })
    expect(insertAt('ab\ncd', 3, '![](a.png)').text).toBe('ab\n![](a.png)\ncd')
  })
})

describe('pinned keys', () => {
  it('inbox · summary · trash are not page paths', () => {
    expect([INBOX, SUMMARY, TRASH].every(isPinned)).toBe(true)
    expect(isPinned('roadmap')).toBe(false)
  })
})
