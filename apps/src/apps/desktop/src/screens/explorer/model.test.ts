import { describe, expect, it } from 'vitest'
import type { FolderRow, FolderTree, Item, TaskStatus } from '../../api-types'
import { ARCHIVE_KEY, containerKey, GROUP_KEY, layout, locOf, Model, step } from './model'

const folder = (id: string, o: Partial<FolderRow> = {}): FolderRow => ({ id, project: null, parent_id: null, kind: 'folder', name: id, emoji: null, archived_at: null, created_at: 0, updated_at: 0, ...o })
const task = (id: string, status: TaskStatus, project: string | null = null) => ({ id, ref: `#${id}`, kind: 'task', title: id, status, project }) as Item

const tree: FolderTree = {
  workspace: 'acme',
  kinds: [
    { id: 'project', name: null, emoji: '📦', preset: true },
    { id: 'epic', name: null, emoji: '🎯', preset: true },
    { id: 'folder', name: null, emoji: '📁', preset: true },
  ],
  folders: [
    folder('web', { kind: 'project', project: 'acme/web' }),
    folder('login', { kind: 'epic', project: 'acme/web', parent_id: 'web' }),
    folder('old', { project: 'acme/web', parent_id: 'web', archived_at: 1 }),
    folder('notes', { emoji: '📚' }),
  ],
  links: [
    { task_id: 'a', folder_id: 'login' },
    { task_id: 'gone', folder_id: 'old' },
  ],
  cells: [],
}
const tasks = [task('a', 'todo', 'acme/web'), task('b', 'in_progress', 'acme/web'), task('c', 'in_review', 'acme/web'), task('d', 'backlog', 'acme/web'), task('gone', 'todo', 'acme/web'), task('e', 'todo'), task('f', 'in_progress'), task('g', 'done', 'acme/web'), task('h', 'canceled')]
const m = new Model(tree, tasks)
const keys = (folder: string | null, view: 'folder' | 'active' | 'archive' = 'folder') => m.entries({ folder, view }).map((e) => e.key)

describe('Explorer 폴더 화면의 자리', () => {
  it('할 일은 넣어 둔 폴더, 없으면 그 project 폴더, 그것도 없으면 맨 위에 보인다', () => {
    expect(m.placeOf(tasks[0]!)).toBe('login')
    expect(m.placeOf(tasks[1]!)).toBe('web')
    expect(m.placeOf(tasks[5]!)).toBeNull()
    expect(m.placeOf(tasks[4]!), '보관한 폴더에 있던 할 일은 project 폴더로').toBe('web')
    expect(m.linkOf(tasks[1]!)).toBeNull()
  })

  it('맨 위: project 폴더 → 내 폴더 → 보관함 → 진행 중 묶음 → 그 밖의 할 일. 노트 · 메일 · 사람은 없다', () => {
    expect(keys(null)).toEqual(['folder:web', 'folder:notes', ARCHIVE_KEY, GROUP_KEY, 'task:e'])
    expect(m.entries({ folder: null, view: 'folder' }).map((e) => e.type)).toEqual(['folder', 'folder', 'archive', 'group', 'task'])
  })

  it('새 할 일은 보고 있는 폴더와 그 project 로 간다', () => {
    expect(m.newTaskAt({ folder: null, view: 'folder' })).toEqual({ project: null, folder: null, here: true })
    expect(m.newTaskAt({ folder: 'web', view: 'folder' })).toEqual({ project: 'acme/web', folder: null, here: true })
    expect(m.newTaskAt({ folder: 'login', view: 'folder' })).toEqual({ project: 'acme/web', folder: 'login', here: true })
    expect(m.newTaskAt({ folder: 'web', view: 'active' }), '묶음 「진행 중」에서는 그 폴더로').toEqual({ project: 'acme/web', folder: null, here: true })
    expect(m.newTaskAt({ folder: 'notes', view: 'folder' })).toEqual({ project: null, folder: 'notes', here: true })
    expect(m.newTaskAt({ folder: 'login', view: 'folder' }, 'acme/web')).toEqual({ project: 'acme/web', folder: 'login', here: true })
    expect(m.newTaskAt({ folder: 'login', view: 'folder' }, 'acme/api'), '다른 project 를 고르면 그 project 로만').toEqual({ project: 'acme/api', folder: null, here: false })
    expect(m.newTaskAt({ folder: null, view: 'folder' }, 'acme/api')).toEqual({ project: 'acme/api', folder: null, here: false })
  })

  it('승인 · 결과 확인을 기다리는 할 일은 묶음과 검토 수에 들고, 끝난 할 일은 보관함에 그대로다', () => {
    const w = new Model(tree, tasks, new Set(['#a', '#d', '#e', '#g']))
    const at = (folder: string | null) => w.entries({ folder, view: 'folder' }).map((e) => e.key)
    expect(at(null)).toEqual(['folder:web', 'folder:notes', ARCHIVE_KEY, GROUP_KEY])
    expect(at('login')).toEqual([GROUP_KEY])
    expect(w.counts('web')).toMatchObject({ todo: 1, backlog: 0, in_progress: 1, in_review: 3, done: 1 })
    expect(w.archive().tasks.map((x) => x.id)).toEqual(['g', 'h'])
    expect(tasks[0]!.status, '저장된 상태는 바꾸지 않는다').toBe('todo')
  })

  it('project 폴더 안: 하위 폴더, 진행 중 · 검토 중 묶음, 그 밖의 할 일은 파일', () => {
    expect(keys('web')).toEqual(['folder:login', GROUP_KEY, 'task:d', 'task:gone'])
    expect(keys('web', 'active')).toEqual(['task:b', 'task:c'])
    expect(keys('login')).toEqual(['task:a'])
    expect(keys('notes')).toEqual([])
  })

  it('보관함: 끝난 할 일과 보관한 폴더', () => {
    expect(keys(null, 'archive')).toEqual(['folder:old', 'task:g', 'task:h'])
  })

  it('폴더별 수는 아래 폴더까지 센다', () => {
    const c = m.counts('web')
    expect([c.todo, c.in_progress, c.in_review, c.backlog, c.done]).toEqual([2, 1, 1, 1, 1])
    expect(m.path('login').map((f) => f.id)).toEqual(['web', 'login'])
  })

  it('기본 폴더는 이모지를 얹지 않고, 고른 이모지가 종류보다 앞선다', () => {
    expect(m.emojiOf(tree.folders[0]!)).toBe('📦')
    expect(m.emojiOf(tree.folders[1]!)).toBe('🎯')
    expect(m.emojiOf(tree.folders[3]!)).toBe('📚')
    expect(m.emojiOf(folder('x'))).toBeNull()
  })

  it('없어진 폴더 주소는 맨 위로 푼다', () => {
    expect(m.resolve(locOf({ key: 'nope', tab: 'active' }))).toEqual({ folder: null, view: 'folder' })
    expect(m.resolve(locOf({ key: 'old' }))).toEqual({ folder: null, view: 'folder' })
    expect(m.resolve(locOf({ key: 'web', tab: 'active' }))).toEqual({ folder: 'web', view: 'active' })
    expect(m.resolve(locOf({ key: 'web', tab: 'archive' }))).toEqual({ folder: null, view: 'archive' })
    expect(containerKey({ folder: 'web', view: 'active' })).toBe('group:web')
    expect(containerKey({ folder: null, view: 'folder' })).toBe('desktop')
    expect(containerKey({ folder: null, view: 'archive' })).toBe('archive')
  })
})

describe('아이콘 칸', () => {
  it('저장한 칸을 먼저 놓고 나머지는 첫 빈칸에', () => {
    const cells = layout(['a', 'b', 'c'], new Map([['c', { x: 0, y: 0 }]]), 2)
    expect(Object.fromEntries(cells)).toEqual({ c: { x: 0, y: 0 }, a: { x: 1, y: 0 }, b: { x: 0, y: 1 } })
    expect(layout(['a'], new Map([['a', { x: 5, y: 0 }]]), 2).get('a'), '폭 밖의 칸은 버린다').toEqual({ x: 0, y: 0 })
  })

  it('화살표 키는 그 방향에서 가장 가까운 아이콘으로 간다', () => {
    const cells = layout(['a', 'b', 'c', 'd', 'e'], new Map(), 3)
    expect(step(cells, null, 'right')).toBe('a')
    expect(step(cells, 'a', 'right')).toBe('b')
    expect(step(cells, 'c', 'right'), '끝에서는 그대로').toBe('c')
    expect(step(cells, 'b', 'down')).toBe('e')
    expect(step(cells, 'c', 'down'), '아래 줄에 같은 칸이 없으면 가까운 칸').toBe('e')
    expect(step(cells, 'd', 'up')).toBe('a')
    expect(step(cells, 'e', 'left')).toBe('d')
  })
})
