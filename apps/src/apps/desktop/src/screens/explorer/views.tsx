// Explorer 폴더 화면의 두 보기: 아이콘 칸 격자와 목록. 고르기 · 열기 · 끌기 · 우클릭 · 화살표 키를 같이 쓴다.
import { Card, Checkbox, CountBadge, FileGlyph, FolderGlyph, IconGrid, IconTile, ListRow, iconCell, type FileTone } from '@tting-task-manager/ui'
import { Archive } from 'lucide-react'
import * as React from 'react'
import type { FolderRow, FolderTree, ProjectInfo, TaskStatus } from '../../api-types'
import { ago, useT } from '../../i18n'
import type { LiveKinds } from '../../parts/live'
import { LiveBadge, liveLabel, StatusIcon, statusLabel, TaskRow, TidyBadge, tidyLabel, tidyOf } from '../../parts/task'
import { projectStateKey } from '../../parts/place'
import { kindLabel } from './dialogs'
import { containerKey, isOpen, layout, step, type Cell, type Dir, type Entry, type Loc, type Model } from './model'

export type Drag = { type: 'folder' | 'task'; id: string }
export interface DropTarget {
  accepts: (d: Drag) => boolean
  drop: (d: Drag) => void
}
/** 합치기 모드: 할 일을 누르면 열지 않고 고른다 */
export interface Picking {
  has: (ref: string) => boolean
  toggle: (ref: string) => void
}
type DragHandlers = Pick<React.ComponentProps<'div'>, 'onDragOver' | 'onDragLeave' | 'onDrop'>

const DRAG_TYPE = 'application/x-tting-task-manager-explorer'
let dragging: Drag | null = null
/** 지금 끄는 것 (dragover 에서는 dataTransfer 내용을 읽을 수 없다) */
export const currentDrag = () => dragging

interface Shared {
  m: Model
  loc: Loc
  entries: Entry[]
  /** 보관함에 든 끝난 할 일 수 */
  archived: number
  picking: Picking | null
  /** project 참조 → 받은 상태 · 작업 폴더 */
  projects: Map<string, ProjectInfo>
  live: LiveKinds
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

/** 목록 보기에서 폴더 그림 대신 보이는 이모지 · 아이콘 */
const Mark = ({ children }: { children: React.ReactNode }) => (
  <span aria-hidden className="-mx-0.75 inline-flex h-4 w-5 items-center justify-center text-sub leading-none [&_svg]:size-4 [&_svg]:stroke-ink2">
    {children}
  </span>
)

/** 합치기 모드에서 할 일에 얹는 체크 칸 (누르기는 칸 전체가 받는다) */
const PickMark = ({ on }: { on: boolean }) => (
  <span aria-hidden className="pointer-events-none inline-flex rounded-sm bg-bg">
    <Checkbox checked={on} tabIndex={-1} />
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

function useLook(m: Model, archived: number, projects: Map<string, ProjectInfo>): (e: Entry) => Look {
  const t = useT()
  return (e) => {
    if (e.type === 'task') {
      const s = m.shown(e.task)
      return {
        label: e.task.title ?? t('explorer.untitled'),
        sub: statusLabel(s),
        kind: t('explorer.kind_task'),
        glyph: () => <FileGlyph tone={TONE[s]} dashed={s === 'backlog'} />,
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
        review: e.tasks.filter((x) => m.shown(x) === 'in_review').length,
        updated: null,
      }
    if (e.type === 'archive')
      return {
        label: t('explorer.archive'),
        sub: t('explorer.sub_archive', { n: archived }),
        kind: t('explorer.archive'),
        glyph: (small) => (small ? <Mark>{<Archive />}</Mark> : <FolderGlyph mark={<Archive />} />),
        review: 0,
        updated: null,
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
      review: under.filter((x) => m.shown(x) === 'in_review').length,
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

function dragProps(e: Entry, loc: Loc, picking: Picking | null): Pick<React.ComponentProps<'div'>, 'draggable' | 'onDragStart' | 'onDragEnd'> {
  const d = picking ? null : dragOf(e, loc)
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

type Keys = Pick<Shared, 'entries' | 'selected' | 'onOpen' | 'onUp' | 'onArchive' | 'onRename' | 'onSelect' | 'mover' | 'picking'> & { onStopPicking: () => void }

/** 폴더 화면이 듣는 키: Enter 열기 · ⌘↑ 위로 · F2 이름 · ⌘⌫ 보관 · 화살표 이동. 합치기 모드에서는 Enter · 빈칸이 고르고 Esc 가 끝낸다 */
export function onKeys(e: React.KeyboardEvent, p: Keys) {
  const mod = e.metaKey || e.ctrlKey
  const cur = p.entries.find((x) => x.key === p.selected)
  const dir = ARROWS[e.key]
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || (e.target instanceof HTMLElement && e.target.isContentEditable)) return
  if (p.picking && cur?.type === 'task' && (e.key === 'Enter' || e.key === ' ')) p.picking.toggle(cur.task.ref)
  else if (p.picking && e.key === 'Escape') p.onStopPicking()
  else if (p.picking && (e.key === 'F2' || (e.key === 'Backspace' && mod))) return
  else if (e.key === 'Enter' && cur) p.onOpen(cur)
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
  const look = useLook(p.m, p.archived, p.projects)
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
            const pick = p.picking && e.type === 'task' ? { on: p.picking.has(e.task.ref), toggle: () => p.picking?.toggle(e.task.ref) } : null
            const live = e.type === 'task' ? p.live.get(e.task.ref) : undefined
            const tidy = e.type === 'task' ? tidyOf(e.task) : null
            const badge = live ? <LiveBadge kind={live} /> : null
            const mark = e.type === 'task' && tidy && (!live || live === 'working') ? <TidyBadge item={e.task} /> : badge
            const review = l.review ? <CountBadge n={l.review} tone="accent" /> : undefined
            return (
              <IconTile
                key={e.key}
                data-entry={e.key}
                data-entry-type={e.type}
                tabIndex={p.selected === e.key || (!p.selected && i === 0) ? 0 : -1}
                cell={cells.get(e.key)}
                aria-label={[l.label, l.sub, tidy && tidyLabel(tidy.state), live && liveLabel(live)].filter(Boolean).join(', ')}
                glyph={l.glyph(false)}
                label={l.label}
                sub={mark ?? l.sub}
                badge={pick ? <PickMark on={pick.on} /> : review}
                data-picked={pick ? pick.on : undefined}
                selected={pick ? pick.on : p.selected === e.key}
                over={p.over === e.key}
                onClick={() => (pick ? (p.onSelect(e.key), pick.toggle()) : p.onSelect(e.key))}
                onFocus={() => p.selected !== e.key && p.onSelect(e.key)}
                onDoubleClick={() => !pick && p.onOpen(e)}
                onContextMenu={(ev) => (p.picking ? ev.preventDefault() : p.onMenu(ev, e))}
                {...dragProps(e, p.loc, p.picking)}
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
  const look = useLook(p.m, p.archived, p.projects)
  const t = useT()
  const keys = p.entries.map((e) => e.key)
  p.mover.current = (dir) => {
    const i = p.selected ? keys.indexOf(p.selected) : -1
    const next = dir === 'up' ? i - 1 : dir === 'down' ? i + 1 : i
    return keys[Math.max(0, Math.min(keys.length - 1, next))] ?? null
  }
  return (
    <div className="mx-auto max-w-page-wide px-screen-x py-4">
      <Card className="p-1" data-list-view>
        {p.entries.map((e) => {
          const l = look(e)
          const pick = p.picking && e.type === 'task' ? { on: p.picking.has(e.task.ref), toggle: () => p.picking?.toggle(e.task.ref) } : null
          const row = {
            'data-entry': e.key,
            'data-entry-type': e.type,
            'data-picked': pick ? pick.on : undefined,
            selected: pick ? pick.on : p.selected === e.key,
            className: p.over === e.key ? 'bg-accent-soft' : undefined,
            onClick: () => (pick ? (p.onSelect(e.key), pick.toggle()) : p.onSelect(e.key)),
            onDoubleClick: () => !pick && p.onOpen(e),
            onContextMenu: (ev: React.MouseEvent) => (p.picking ? ev.preventDefault() : p.onMenu(ev, e)),
          }
          const updated = <span className="w-16 text-right">{l.updated ? ago(l.updated) : ''}</span>
          return (
            <div key={e.key} {...dragProps(e, p.loc, p.picking)} {...p.dropProps(e.key, p.targetOf(e))}>
              {e.type === 'task' ? (
                <TaskRow
                  item={e.task}
                  live={p.live.get(e.task.ref)}
                  waits={p.m.waits.has(e.task.ref)}
                  trail={updated}
                  merge={pick ? { checked: pick.on, keep: false, onToggle: pick.toggle } : undefined}
                  {...row}
                />
              ) : (
                <ListRow
                  leading={l.glyph(true)}
                  title={l.label}
                  meta={
                    <>
                      {l.review ? <CountBadge n={l.review} tone="accent" /> : null}
                      <span>{l.sub || l.kind}</span>
                      {updated}
                    </>
                  }
                  // 할 일 줄의 ⋯ 자리만큼 비워 시각을 한 줄로 맞춘다
                  actions={<span className="size-6" />}
                  aria-label={`${l.label}, ${l.sub || l.kind}`}
                  {...row}
                />
              )}
            </div>
          )
        })}
      </Card>
      <p className="sr-only">{t('explorer.view_list')}</p>
    </div>
  )
}
