import { describe, expect, it } from 'vitest'
import { closePane, dropZone, fitPanes, movePane, paneLeaf, paneLeaves, paneMinSize, type PaneNode, parsePanes, placePanes, prunePanes, replacePane, resizePanes, roomySide, splitPane, swapPanes } from '../src/lib/pane-tree'

const box = { x: 0, y: 0, w: 1001, h: 600 }
/** a | (b / c) */
const tree = splitPane(splitPane(paneLeaf('a'), 'a', 'b', 'right'), 'b', 'c', 'bottom')

describe('pane layout', () => {
  it('splits, and flattens panes that were split the same way twice', () => {
    expect(paneLeaves(tree)).toEqual(['a', 'b', 'c'])
    const row = splitPane(splitPane(paneLeaf('a'), 'a', 'b', 'right'), 'b', 'c', 'right') as Extract<PaneNode, { split: string }>
    expect(row.panes).toHaveLength(3)
    expect(row.sizes).toEqual([0.5, 0.25, 0.25])
    expect(paneLeaves(splitPane(paneLeaf('a'), 'a', 'b', 'left'))).toEqual(['b', 'a'])
  })

  it('closes a pane and gives its place to the rest', () => {
    expect(closePane(tree, 'c')).toEqual(splitPane(paneLeaf('a'), 'a', 'b', 'right'))
    expect(closePane(paneLeaf('a'), 'a')).toBeNull()
    expect(paneLeaves(prunePanes(tree, (o) => o !== 'a')!)).toEqual(['b', 'c'])
    expect(prunePanes(paneLeaf('a'), () => false)).toBeNull()
  })

  it('swaps, replaces and moves without losing or doubling a pane', () => {
    expect(paneLeaves(swapPanes(tree, 'a', 'c'))).toEqual(['c', 'b', 'a'])
    expect(paneLeaves(replacePane(tree, 'b', 'd'))).toEqual(['a', 'd', 'c'])
    expect(paneLeaves(movePane(tree, 'c', 'a', 'left'))).toEqual(['c', 'a', 'b'])
    expect(movePane(tree, 'a', 'a', 'left')).toBe(tree)
  })

  it('places panes with a line between them', () => {
    const { panes, edges } = placePanes(tree, box)
    expect(panes.get('a')).toEqual({ x: 0, y: 0, w: 500, h: 600 })
    expect(panes.get('c')).toEqual({ x: 501, y: 300.5, w: 500, h: 299.5 })
    expect(edges.map((e) => [e.split, e.path, e.at])).toEqual([
      ['row', [], 0],
      ['col', [1], 0],
    ])
  })

  it('never lets a pane get smaller than the minimum', () => {
    expect(paneMinSize(tree)).toEqual({ w: 641, h: 401 })
    expect(fitPanes(700, [0.9, 0.1], [320, 320])).toEqual([380, 320])
    expect(fitPanes(500, [0.5, 0.5], [320, 320])).toEqual([320, 320])
    const wide = placePanes(resizePanes(tree, { path: [], at: 0 }, 9999, box), box)
    expect(wide.panes.get('b')!.w).toBe(320)
    const tall = placePanes(resizePanes(tree, { path: [1], at: 0 }, -9999, box), box)
    expect(tall.panes.get('b')!.h).toBe(200)
    expect(tall.panes.get('a')!.w).toBe(500)
  })

  it('reads a saved layout, and nothing else', () => {
    expect(parsePanes(JSON.parse(JSON.stringify(tree)))).toEqual(tree)
    for (const bad of [null, {}, { open: '' }, { split: 'row', sizes: [1], panes: [] }, { split: 'row', sizes: [1, 0], panes: [paneLeaf('a'), paneLeaf('b')] }, { split: 'row', sizes: [1, 1], panes: [paneLeaf('a'), paneLeaf('a')] }])
      expect(parsePanes(bad)).toBeNull()
  })

  it('drops at an edge or in the middle', () => {
    const size = { w: 400, h: 400 }
    expect(dropZone(200, 200, size)).toBe('center')
    expect(dropZone(20, 200, size)).toBe('left')
    expect(dropZone(200, 390, size)).toBe('bottom')
  })

  it('splits sideways while there is room', () => {
    expect(roomySide({ w: 900, h: 600 })).toBe('right')
    expect(roomySide({ w: 500, h: 600 })).toBe('bottom')
    expect(roomySide({ w: 500, h: 300 })).toBe('right')
    expect(roomySide(undefined)).toBe('right')
  })
})
