// 고정 자료: Explorer 폴더. 서버 `folders.*` 의 규칙을 작게 옮겼다 (project 폴더는 맨 위 · 폴더 안 할 일은 그 project 를 따른다).
import { emitLocal } from '../api'
import type { FolderKind, FolderRow } from '../api-types'
import { EMPTY, newId, NOW, TASKS } from './data'
import { WORKSPACES } from './system'
import { FixtureError, type Handlers } from './types'

type Row = FolderRow & { workspace: string }
const DAY = 86_400_000
const changed = (scope: string) => setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), 0)

const KINDS: (FolderKind & { workspace: string | null })[] = [
  { id: 'project', name: null, emoji: '📦', preset: true, workspace: null },
  { id: 'epic', name: null, emoji: '🎯', preset: true, workspace: null },
  { id: 'story', name: null, emoji: '📖', preset: true, workspace: null },
  { id: 'sprint', name: null, emoji: '🏃', preset: true, workspace: null },
  { id: 'milestone', name: null, emoji: '🚩', preset: true, workspace: null },
  { id: 'folder', name: null, emoji: '📁', preset: true, workspace: null },
]

const row = (id: string, name: string, o: Partial<Row> = {}): Row => ({
  id,
  workspace: 'acme',
  project: null,
  parent_id: null,
  kind: 'folder',
  name,
  emoji: null,
  archived_at: null,
  created_at: NOW - 20 * DAY,
  updated_at: NOW - DAY,
  ...o,
})

const projectRow = (ws: string, name: string) => row(`FP-${ws}-${name}`, name, { workspace: ws, kind: 'project', project: `${ws}/${name}` })

const folders: Row[] = [
  ...WORKSPACES.flatMap((w) => w.projects.map((p) => projectRow(w.name, p.name))),
  ...(EMPTY
    ? []
    : [
        row('F-launch', 'Q1 launch', { kind: 'epic', project: 'acme/web', parent_id: 'FP-acme-web' }),
        row('F-reading', 'Reading list', { emoji: '📚' }),
        row('F-sprint41', 'Sprint 41', { kind: 'sprint', archived_at: NOW - 3 * DAY }),
      ]),
]
const links = new Map<string, string>(EMPTY ? [] : [['T1002', 'F-launch']])
const cells: { workspace: string; container: string; entry: string; x: number; y: number }[] = []

/** 설정의 project 마다 project 폴더 하나 (서버 `sync_projects` 와 같다) */
function syncProjects(ws: string): void {
  const refs = (WORKSPACES.find((w) => w.name === ws)?.projects ?? []).map((p) => ({ ref: `${ws}/${p.name}`, name: p.name }))
  for (const p of refs) {
    const f = folders.find((x) => x.workspace === ws && x.kind === 'project' && x.project === p.ref)
    if (f) (f.archived_at = null), (f.name = p.name)
    else folders.push(projectRow(ws, p.name))
  }
  for (const f of folders) if (f.workspace === ws && f.kind === 'project' && !f.archived_at && !refs.some((p) => p.ref === f.project)) f.archived_at = Date.now()
}

/** project 이름이 바뀌면 그 폴더와 아래 폴더가 새 참조를 따른다 */
export function retargetFolders(from: string, to: string): void {
  for (const f of folders) if (f.project === from) f.project = to
}

const get = (id: string): Row => {
  const f = folders.find((x) => x.id === id)
  if (!f) throw new FixtureError('not_found', `folder ${id}`)
  return f
}
const subtree = (id: string): string[] => [id, ...folders.filter((f) => f.parent_id === id).flatMap((f) => subtree(f.id))]
const taskOf = (ref: string) => {
  const t = TASKS.find((x) => x.ref === ref || x.id === ref)
  if (!t) throw new FixtureError('not_found', `task ${ref}`)
  return t
}
const unique = (f: Pick<Row, 'workspace' | 'parent_id' | 'name'>, self?: string) => {
  if (folders.some((x) => x.id !== self && x.workspace === f.workspace && x.parent_id === f.parent_id && x.name === f.name))
    throw new FixtureError('invalid', 'A folder with this name is already here.')
}
const retag = (taskIds: string[], project: string | null) => {
  for (const t of TASKS) if (taskIds.includes(t.id)) t.project = project
  if (taskIds.length) changed('tasks')
}

export default {
  'folders.tree': ({ workspace }) => {
    const ws = workspace ?? WORKSPACES[0]!.name
    syncProjects(ws)
    const mine = folders.filter((f) => f.workspace === ws)
    const ids = new Set(mine.map((f) => f.id))
    return {
      workspace: ws,
      kinds: KINDS.filter((k) => !k.workspace || k.workspace === ws).map(({ workspace: _w, ...k }) => k),
      folders: mine.map(({ workspace: _w, ...f }) => f).sort((a, b) => a.name.localeCompare(b.name)),
      links: [...links].filter(([, f]) => ids.has(f)).map(([task_id, folder_id]) => ({ task_id, folder_id })),
      cells: cells.filter((c) => c.workspace === ws).map(({ workspace: _w, ...c }) => c),
    }
  },
  'folders.create': ({ workspace, parent_id, kind, name, emoji }) => {
    const ws = workspace ?? WORKSPACES[0]!.name
    const parent = parent_id ? get(parent_id) : null
    const f = row(newId('01JFD'), name.trim(), { workspace: ws, parent_id: parent?.id ?? null, project: parent?.project ?? null, kind: kind ?? 'folder', emoji: emoji || null, created_at: Date.now(), updated_at: Date.now() })
    if (!f.name) throw new FixtureError('invalid', 'Enter a folder name.')
    unique(f)
    folders.push(f)
    changed('folders')
    return { id: f.id }
  },
  'folders.update': ({ id, name, emoji, kind }) => {
    const f = get(id)
    if (name !== undefined) (unique({ ...f, name: name.trim() }, id), (f.name = name.trim()))
    if (emoji !== undefined) f.emoji = emoji || null
    if (kind) f.kind = kind
    f.updated_at = Date.now()
    changed('folders')
    return { ok: true }
  },
  'folders.move': ({ id, parent_id }) => {
    const f = get(id)
    const ids = subtree(id)
    const to = parent_id ? get(parent_id) : null
    if (f.kind === 'project') throw new FixtureError('invalid', 'Project folders stay at the top.')
    if (to && ids.includes(to.id)) throw new FixtureError('invalid', 'A folder cannot go into itself.')
    unique({ ...f, parent_id: to?.id ?? null }, id)
    f.parent_id = to?.id ?? null
    const project = to?.project ?? null
    const moved = project !== f.project ? [...links].filter(([, x]) => ids.includes(x)).map(([t]) => t) : []
    for (const x of folders) if (ids.includes(x.id)) x.project = project
    retag(moved, project)
    changed('folders')
    return { ok: true, retagged: moved.length }
  },
  'folders.archive': ({ id, archived = true }) => {
    get(id).archived_at = archived ? Date.now() : null
    changed('folders')
    return { ok: true }
  },
  'folders.delete': ({ id }) => {
    for (const x of subtree(get(id).id)) {
      folders.splice(folders.findIndex((f) => f.id === x), 1)
      for (const [t, f] of links) if (f === x) links.delete(t)
    }
    changed('folders')
    return { ok: true }
  },
  'folders.place': ({ ref, folder_id }) => {
    const t = taskOf(ref)
    const to = folder_id ? get(folder_id) : null
    if (to) links.set(t.id, to.id)
    else links.delete(t.id)
    const project = to?.project ?? null
    if (project !== t.project) retag([t.id], project)
    changed('folders')
    return { ok: true, project }
  },
  'folders.restore_task': ({ ref }) => {
    const t = taskOf(ref)
    const f = links.get(t.id)
    if (f && get(f).archived_at) links.delete(t.id)
    changed('folders')
    return { ok: true }
  },
  'folders.cell': ({ workspace, container, entry, x, y }) => {
    const ws = workspace ?? WORKSPACES[0]!.name
    for (let i = cells.length - 1; i >= 0; i--) {
      const c = cells[i]!
      if (c.workspace === ws && c.container === container && (c.entry === entry || (c.x === x && c.y === y))) cells.splice(i, 1)
    }
    cells.push({ workspace: ws, container, entry, x, y })
    changed('folders')
    return { ok: true }
  },
  'folders.kind_create': ({ workspace, name, emoji }) => {
    const k = { id: newId('01JFK'), name: name.trim(), emoji, preset: false, workspace: workspace ?? WORKSPACES[0]!.name }
    KINDS.push(k)
    changed('folders')
    return { id: k.id }
  },
} satisfies Handlers
