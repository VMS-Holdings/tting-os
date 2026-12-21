// Explorer 폴더 화면의 순수 계산: 할 일(앱 items)과 폴더 표(window_*)로 자리 · 묶음 · 보관함 · 아이콘 칸을 정한다.
import type { FolderKind, FolderRow, FolderTree, Item, TaskStatus } from '../../api-types'
import { TASK_STATUSES } from '../../api-types'
import { NO_WAITS, shownOf, type Waits } from '../../parts/shown-status'

/** 묶음 폴더 「진행 중」에 모으는 상태 */
export const GROUPED: readonly TaskStatus[] = ['in_progress', 'in_review']
const CLOSED: readonly TaskStatus[] = ['done', 'canceled']
/** 맨 위에만 있는 보관함 (끝난 할 일) */
export const ARCHIVE_KEY = 'sys:archive'

/** `null` 은 workspace 맨 위 */
export type Place = string | null
export type LocView = 'folder' | 'active' | 'archive'
export interface Loc {
  folder: Place
  view: LocView
}

export type Entry =
  | { key: string; type: 'folder'; folder: FolderRow }
  | { key: string; type: 'group'; tasks: Item[] }
  | { key: string; type: 'task'; task: Item }
  | { key: string; type: 'archive' }

const statusOf = (t: Item): TaskStatus => t.status ?? 'todo'
export const isOpen = (t: Item) => !CLOSED.includes(statusOf(t))
export const GROUP_KEY = 'group:active'

/** 아이콘 자리를 저장하는 칸 이름 */
export const containerKey = (l: Loc) =>
  l.view === 'archive' ? 'archive' : l.view === 'active' ? `group:${l.folder ?? 'desktop'}` : l.folder ? `folder:${l.folder}` : 'desktop'

export class Model {
  readonly byId: Map<string, FolderRow>
  private readonly link: Map<string, string>
  private readonly projectFolder: Map<string, string>

  constructor(
    readonly tree: FolderTree,
    readonly tasks: Item[],
    /** 승인 · 결과 확인을 기다려 「검토」에 보이는 할 일 */
    readonly waits: Waits = NO_WAITS,
  ) {
    this.byId = new Map(tree.folders.map((f) => [f.id, f]))
    this.link = new Map(tree.links.map((l) => [l.task_id, l.folder_id]))
    this.projectFolder = new Map(tree.folders.filter((f) => f.kind === 'project' && !f.archived_at && f.project).map((f) => [f.project as string, f.id]))
  }

  shown(t: Item): TaskStatus {
    return shownOf(t, this.waits) ?? 'todo'
  }

  isGrouped(t: Item): boolean {
    return GROUPED.includes(this.shown(t))
  }

  /** 보관한 폴더 아래의 폴더는 함께 숨는다 */
  live(id: string): boolean {
    for (let f = this.byId.get(id); f; f = f.parent_id ? this.byId.get(f.parent_id) : undefined) if (f.archived_at) return false
    return this.byId.has(id)
  }

  /** 할 일이 보이는 자리: 넣어 둔 폴더 → 그 project 의 폴더 → 맨 위 */
  placeOf(t: Item): Place {
    const f = this.link.get(t.id)
    if (f && this.live(f)) return f
    return (t.project && this.projectFolder.get(t.project)) || null
  }

  /** 넣어 둔 폴더 (project 폴더에 그냥 보이는 것은 null) */
  linkOf(t: Item): Place {
    const f = this.link.get(t.id)
    return f && this.live(f) ? f : null
  }

  folders(at: Place): FolderRow[] {
    return this.tree.folders
      .filter((f) => f.parent_id === at && !f.archived_at)
      .sort((a, b) => Number(b.kind === 'project') - Number(a.kind === 'project') || a.name.localeCompare(b.name))
  }

  openTasks(at: Place): Item[] {
    return this.tasks.filter((t) => isOpen(t) && this.placeOf(t) === at)
  }

  /** 맨 위부터 */
  path(at: Place): FolderRow[] {
    const out: FolderRow[] = []
    for (let f = at ? this.byId.get(at) : undefined; f; f = f.parent_id ? this.byId.get(f.parent_id) : undefined) out.unshift(f)
    return out
  }

  subtree(id: string): Set<string> {
    const out = new Set([id])
    let grew = true
    while (grew) {
      grew = false
      for (const f of this.tree.folders) if (f.parent_id && out.has(f.parent_id) && !out.has(f.id)) (out.add(f.id), (grew = true))
    }
    return out
  }

  /** 폴더와 그 아래 폴더의 할 일 (끝난 것 포함) */
  tasksUnder(id: string): Item[] {
    const sub = this.subtree(id)
    return this.tasks.filter((t) => {
      const p = this.placeOf(t)
      return p !== null && sub.has(p)
    })
  }

  counts(id: string): Record<TaskStatus, number> {
    const c = Object.fromEntries(TASK_STATUSES.map((s) => [s, 0])) as Record<TaskStatus, number>
    for (const t of this.tasksUnder(id)) c[this.shown(t)]++
    return c
  }

  kind(id: string): FolderKind | undefined {
    return this.tree.kinds.find((k) => k.id === id)
  }

  /** 폴더에 얹는 이모지. 기본 폴더는 얹지 않는다 */
  emojiOf(f: FolderRow): string | null {
    return f.emoji ?? (f.kind === 'folder' ? null : (this.kind(f.kind)?.emoji ?? null))
  }

  archive(): { tasks: Item[]; folders: FolderRow[] } {
    return {
      tasks: this.tasks.filter((t) => !isOpen(t)),
      folders: this.tree.folders.filter((f) => f.archived_at && f.kind !== 'project'),
    }
  }

  /** 있는 자리인가 (지워진 폴더 주소로 들어오면 맨 위로) */
  resolve(l: Loc): Loc {
    if (l.view === 'archive') return { folder: null, view: 'archive' }
    const folder = l.folder && this.live(l.folder) ? l.folder : null
    return { folder, view: l.folder && !folder ? 'folder' : l.view }
  }

  /** 이 자리에서 만든 할 일이 갈 곳. 고른 project 가 이 폴더의 것과 다르면 그 project 로만 보낸다 (`here` 가 false) */
  newTaskAt(l: Loc, picked?: string): { project: string | null; folder: string | null; here: boolean } {
    const at = l.view === 'archive' || !l.folder ? undefined : this.byId.get(l.folder)
    if (picked && picked !== at?.project) return { project: picked, folder: null, here: false }
    return { project: at?.project ?? null, folder: at && at.kind !== 'project' ? at.id : null, here: true }
  }

  /** 그 자리에 보이는 것: 폴더 → (맨 위만) 보관함 → 묶음 「진행 중」 → 그 밖의 할 일 */
  entries(l: Loc): Entry[] {
    if (l.view === 'archive') {
      const a = this.archive()
      return [...a.folders.map((f) => folderEntry(f)), ...a.tasks.map(taskEntry)]
    }
    const open = this.openTasks(l.folder)
    const grouped = open.filter((t) => this.isGrouped(t))
    if (l.view === 'active') return grouped.map(taskEntry)
    return [
      ...this.folders(l.folder).map(folderEntry),
      ...(l.folder === null ? [{ key: ARCHIVE_KEY, type: 'archive' as const }] : []),
      ...(grouped.length ? [{ key: GROUP_KEY, type: 'group' as const, tasks: grouped }] : []),
      ...open.filter((t) => !this.isGrouped(t)).map(taskEntry),
    ]
  }
}

const folderEntry = (folder: FolderRow): Entry => ({ key: `folder:${folder.id}`, type: 'folder', folder })
const taskEntry = (task: Item): Entry => ({ key: `task:${task.id}`, type: 'task', task })

export type Cell = { x: number; y: number }

/** 저장한 칸을 먼저 놓고, 나머지는 읽는 순서로 첫 빈칸에 */
export function layout(entries: string[], saved: Map<string, Cell>, columns: number): Map<string, Cell> {
  const cols = Math.max(1, columns)
  const out = new Map<string, Cell>()
  const taken = new Set<string>()
  for (const e of entries) {
    const c = saved.get(e)
    if (c && c.x < cols && !taken.has(`${c.x},${c.y}`)) (out.set(e, c), taken.add(`${c.x},${c.y}`))
  }
  let i = 0
  for (const e of entries) {
    if (out.has(e)) continue
    while (taken.has(`${i % cols},${Math.floor(i / cols)}`)) i++
    const c = { x: i % cols, y: Math.floor(i / cols) }
    out.set(e, c)
    taken.add(`${c.x},${c.y}`)
  }
  return out
}

export type Dir = 'left' | 'right' | 'up' | 'down'

/** 화살표 키: 그 방향에서 가장 가까운 아이콘. 같은 줄을 먼저 본다 */
export function step(cells: Map<string, Cell>, from: string | null, dir: Dir): string | null {
  const cur = from ? cells.get(from) : undefined
  if (!cur) return [...cells.entries()].sort(([, a], [, b]) => a.y - b.y || a.x - b.x)[0]?.[0] ?? null
  const dx = dir === 'left' ? -1 : dir === 'right' ? 1 : 0
  const dy = dir === 'up' ? -1 : dir === 'down' ? 1 : 0
  let best: string | null = null
  let score = Number.POSITIVE_INFINITY
  for (const [k, c] of cells) {
    const along = dx ? (c.x - cur.x) * dx : (c.y - cur.y) * dy
    if (k === from || along <= 0) continue
    const s = (dx ? Math.abs(c.y - cur.y) : Math.abs(c.x - cur.x)) * 1000 + along
    if (s < score) (score = s), (best = k)
  }
  return best ?? from
}

export const locOf = (r: { key?: string; tab?: string }): Loc =>
  r.tab === 'archive' ? { folder: null, view: 'archive' } : { folder: r.key ?? null, view: r.tab === 'active' ? 'active' : 'folder' }
