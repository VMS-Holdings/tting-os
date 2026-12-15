// Explorer 폴더 화면의 두 보기: 아이콘 칸 격자와 목록. 고르기 · 열기 · 끌기 · 우클릭 · 화살표 키를 같이 쓴다.
import { Card, CountBadge, FileGlyph, FolderGlyph, IconGrid, IconTile, ListRow, iconCell, type FileTone } from '@tting-os/ui'
import { Archive, Mail, NotebookPen, Users } from 'lucide-react'
import * as React from 'react'
import type { FolderRow, FolderTree, ProjectInfo, TaskStatus } from '../../api-types'
import { ago, useT, type MsgKey } from '../../i18n'
import { StatusIcon, statusLabel } from '../../parts/task'
import { projectStateKey } from '../../parts/place'
import { kindLabel } from './dialogs'
import { containerKey, isOpen, layout, step, type Cell, type Dir, type Entry, type Loc, type Model, type SystemId } from './model'

export type Drag = { type: 'folder' | 'task'; id: string }
export interface DropTarget {
  accepts: (d: Drag) => boolean
  drop: (d: Drag) => void
}
export type SystemCounts = Record<SystemId, number | null>
type DragHandlers = Pick<React.ComponentProps<'div'>, 'onDragOver' | 'onDragLeave' | 'onDrop'>

const DRAG_TYPE = 'application/x-tting-os-explorer'
let dragging: Drag | null = null
/** 지금 끄는 것 (dragover 에서는 dataTransfer 내용을 읽을 수 없다) */
export const currentDrag = () => dragging

interface Shared {
  m: Model
  loc: Loc
  entries: Entry[]
  counts: SystemCounts
  /** project 참조 → 받은 상태 · 작업 폴더 */
  projects: Map<string, ProjectInfo>
  selected: string | null
  over: string | null
  onSelect: (key: string | null) => void
  onOpen: (e: Entry) => void
  onUp: () => void
  onMenu: (e: React.MouseEvent, entry: Entry | null) => void
  onRename: (f: FolderRow) => void
  onArchive: (e: Entry) => void
  targetOf: (e: Entry) => DropTarget | null
  dropProps: (key: string, target: DropTarget | null) => DragHandlers
  /** 화살표 키가 갈 곳을 보기마다 정해 건다 */
  mover: React.RefObject<(dir: Dir) => string | null>
}

const TONE: Record<TaskStatus, FileTone> = { backlog: 'idle', todo: 'ink', in_progress: 'warn', in_review: 'ok', done: 'done', canceled: 'idle' }
const SYS_ICON: Record<SystemId, React.ReactNode> = {
  note: <NotebookPen />,
  mail: <Mail />,
  people: <Users />,
  archive: <Archive />,
}
const SYS_LABEL: Record<SystemId, MsgKey> = { note: 'shell.nav_note', mail: 'shell.nav_mail', people: 'shell.nav_people', archive: 'explorer.archive' }
const SYS_SUB: Record<SystemId, MsgKey> = { note: 'explorer.sub_pages', mail: 'explorer.sub_mail', people: 'explorer.sub_people', archive: 'explorer.sub_archive' }

/** 목록 보기에서 폴더 그림 대신 보이는 이모지 · 아이콘 */
const Mark = ({ children }: { children: React.ReactNode }) => (
  <span aria-hidden className="inline-flex h-4 w-5 items-center justify-center text-sub leading-none [&_svg]:size-4 [&_svg]:stroke-ink2">
    {children}
  </span>
)

interface Look {
  label: string
  sub: string
  kind: string
  glyph: (small: boolean) => React.ReactNode
  review: number
  updated: string | null
}

function useLook(m: Model, counts: SystemCounts, projects: Map<string, ProjectInfo>): (e: Entry) => Look {
  const t = useT()
  return (e) => {
    if (e.type === 'task') {
      const s = e.task.status ?? 'todo'
      return {
        label: e.task.title ?? t('explorer.untitled'),
        sub: statusLabel(s),
        kind: t('explorer.kind_task'),
        glyph: (small) => <FileGlyph small={small} tone={TONE[s]} dashed={s === 'backlog'} />,
        review: 0,
        updated: e.task.updated_at,
      }
    }
    if (e.type === 'group')
      return {
        label: t('explorer.active'),
        sub: t('explorer.sub_tasks', { n: e.tasks.length }),
        kind: t('explorer.kind_group'),
        glyph: (small) => (small ? <Mark>{<StatusIcon status="in_progress" />}</Mark> : <FolderGlyph mark={<StatusIcon status="in_progress" />} />),
        review: e.tasks.filter((x) => x.status === 'in_review').length,
        updated: null,
      }
    if (e.type === 'system') {
      const n = counts[e.id]
      return {
        label: t(SYS_LABEL[e.id]),
        sub: n === null ? '' : t(SYS_SUB[e.id], { n }),
        kind: t('explorer.kind_screen'),
        glyph: (small) => (small ? <Mark>{SYS_ICON[e.id]}</Mark> : <FolderGlyph mark={SYS_ICON[e.id]} />),
        review: 0,
        updated: null,
      }
    }
    const f = e.folder
    const under = m.tasksUnder(f.id)
    const open = under.filter(isOpen).length
    const kind = kindLabel(m, f.kind, t)
    const waiting = f.kind === 'project' && f.project ? projectStateKey(projects.get(f.project)?.state ?? 'ready') : null
    return {
      label: f.name,
      sub: waiting ? t(waiting) : open ? t('explorer.sub_tasks', { n: open }) : f.kind === 'folder' || f.kind === 'project' ? t('explorer.sub_empty') : kind,
      kind,
      glyph: (small) => (small && m.emojiOf(f) ? <Mark>{m.emojiOf(f)}</Mark> : <FolderGlyph small={small} mark={m.emojiOf(f)} />),
      review: under.filter((x) => x.status === 'in_review').length,
      updated: new Date(f.updated_at).toISOString(),
    }
  }
}

const dragOf = (e: Entry, loc: Loc): Drag | null =>
  loc.view === 'archive'
    ? null
    : e.type === 'task'
      ? { type: 'task', id: e.task.id }
      : e.type === 'folder' && e.folder.kind !== 'project'
        ? { type: 'folder', id: e.folder.id }
        : null

function dragProps(e: Entry, loc: Loc): Pick<React.ComponentProps<'div'>, 'draggable' | 'onDragStart' | 'onDragEnd'> {
  const d = dragOf(e, loc)
  if (!d) return {}
  return {
    draggable: true,
    onDragStart: (ev) => {
      dragging = d
      ev.dataTransfer.setData(DRAG_TYPE, JSON.stringify(d))
      ev.dataTransfer.effectAllowed = 'move'
    },
    onDragEnd: () => {
      dragging = null
    },
  }
}

const ARROWS: Record<string, Dir> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' }

type Keys = Pick<Shared, 'entries' | 'selected' | 'onOpen' | 'onUp' | 'onArchive' | 'onRename' | 'onSelect' | 'mover'>

/** 폴더 화면이 듣는 키: Enter 열기 · ⌘↑ 위로 · F2 이름 · ⌘⌫ 보관 · 화살표 이동 */
export function onKeys(e: React.KeyboardEvent, p: Keys) {
  const mod = e.metaKey || e.ctrlKey
  const cur = p.entries.find((x) => x.key === p.selected)
  const dir = ARROWS[e.key]
  if (e.key === 'Enter' && cur) p.onOpen(cur)
  else if (e.key === 'ArrowUp' && mod) p.onUp()
  else if (e.key === 'Backspace' && mod && cur) p.onArchive(cur)
  else if (e.key === 'F2' && cur?.type === 'folder') p.onRename(cur.folder)
  else if (e.key === 'Escape') p.onSelect(null)
  else if (dir && !mod) {
    const next = p.mover.current(dir)
    if (next) {
      p.onSelect(next)
      e.currentTarget.querySelector<HTMLElement>(`[data-entry="${CSS.escape(next)}"]`)?.focus()
    }
  } else return
  e.preventDefault()
}

export function IconsView(p: Shared & { saved: FolderTree['cells']; onCell: (entry: string, x: number, y: number) => void }) {
  const look = useLook(p.m, p.counts, p.projects)
  const container = containerKey(p.loc)
  const saved = React.useMemo(() => new Map(p.saved.filter((c) => c.container === container).map((c) => [c.entry, { x: c.x, y: c.y }])), [p.saved, container])
  const wrap = React.useRef<HTMLDivElement>(null)
  const placed = React.useRef<{ cells: Map<string, Cell>; columns: number }>({ cells: new Map(), columns: 1 })
  const keys = p.entries.map((e) => e.key)
  p.mover.current = (dir) => step(placed.current.cells, p.selected, dir)

  const onDropCell = (e: React.DragEvent) => {
    const d = currentDrag()
    const grid = wrap.current?.firstElementChild
    const key = d ? `${d.type}:${d.id}` : ''
    if (!grid || !placed.current.cells.has(key)) return
    e.preventDefault()
    const r = grid.getBoundingClientRect()
    const size = iconCell(grid)
    const x = Math.min(placed.current.columns - 1, Math.max(0, Math.floor((e.clientX - r.left) / size.width)))
    p.onCell(key, x, Math.max(0, Math.floor((e.clientY - r.top) / size.height)))
  }

  return (
    <div
      ref={wrap}
      className="min-h-full px-4 pt-3 pb-16"
      onDragOver={(e) => currentDrag() && e.preventDefault()}
      onDrop={onDropCell}
    >
      <IconGrid data-icon-grid>
        {(columns) => {
          const cells = layout(keys, saved, columns)
          placed.current = { cells, columns }
          return p.entries.map((e, i) => {
            const l = look(e)
            const target = p.targetOf(e)
            return (
              <IconTile
                key={e.key}
                data-entry={e.key}
                data-entry-type={e.type}
                tabIndex={p.selected === e.key || (!p.selected && i === 0) ? 0 : -1}
                cell={cells.get(e.key)}
                aria-label={l.sub ? `${l.label}, ${l.sub}` : l.label}
                glyph={l.glyph(false)}
                label={l.label}
                sub={l.sub}
                badge={l.review ? <CountBadge n={l.review} tone="accent" /> : undefined}
                selected={p.selected === e.key}
                over={p.over === e.key}
                onClick={() => p.onSelect(e.key)}
                onFocus={() => p.selected !== e.key && p.onSelect(e.key)}
                onDoubleClick={() => p.onOpen(e)}
                onContextMenu={(ev) => p.onMenu(ev, e)}
                {...dragProps(e, p.loc)}
                {...p.dropProps(e.key, target)}
              />
            )
          })
        }}
      </IconGrid>
    </div>
  )
}

export function ListView(p: Shared) {
  const look = useLook(p.m, p.counts, p.projects)
  const t = useT()
  const keys = p.entries.map((e) => e.key)
  p.mover.current = (dir) => {
    const i = p.selected ? keys.indexOf(p.selected) : -1
    const next = dir === 'up' ? i - 1 : dir === 'down' ? i + 1 : i
    return keys[Math.max(0, Math.min(keys.length - 1, next))] ?? null
  }
  return (
    <div className="mx-auto max-w-page-wide px-6 py-4">
      <Card className="p-1" data-list-view>
        {p.entries.map((e) => {
          const l = look(e)
          return (
            <div key={e.key} {...dragProps(e, p.loc)} {...p.dropProps(e.key, p.targetOf(e))}>
              <ListRow
                data-entry={e.key}
                data-entry-type={e.type}
                leading={l.glyph(true)}
                title={l.label}
                selected={p.selected === e.key}
                className={p.over === e.key ? 'bg-accent-soft' : undefined}
                meta={
                  <>
                    {l.review ? <CountBadge n={l.review} tone="accent" /> : null}
                    <span>{l.sub || l.kind}</span>
                    <span className="w-16 text-right">{l.updated ? ago(l.updated) : ''}</span>
                  </>
                }
                aria-label={`${l.label}, ${l.sub || l.kind}`}
                onClick={() => p.onSelect(e.key)}
                onDoubleClick={() => p.onOpen(e)}
                onContextMenu={(ev) => p.onMenu(ev, e)}
              />
            </div>
          )
        })}
      </Card>
      <p className="sr-only">{t('explorer.view_list')}</p>
    </div>
  )
}
