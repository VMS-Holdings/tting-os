// Explorer 탭의 화면: 프로젝트 · 폴더 · 할 일 · 보관함을 폴더와 파일 아이콘으로 본다. 아래에 떠 있는 입력으로 적은 할 일은 지금 보는 폴더에 들어가고, 할 일 합치기도 이 화면에서 한다.
import { AlertDialog, Banner, Button, Crumbs, EmptyState, ErrorLine, MenuItem, MenuSeparator, PointMenu, Segmented, SkeletonList, toast, type Crumb, type DragPoint, type PaneDrag, usePaneDrop } from '@tting-task-manager/ui'
import { FolderGit2, FolderOpen, FolderPlus, Plus, SquaresUnite } from 'lucide-react'
import * as React from 'react'
import { revealPath } from '../../api'
import type { FolderRow, Item, ProjectInfo, TaskStatus } from '../../api-types'
import { useT } from '../../i18n'
import { DeleteTaskDialog } from '../../parts/delete'
import { useLive } from '../../parts/live'
import { MergeBar, useMerge } from '../../parts/merge'
import { HEAD_LABEL, TaskScreen } from '../../parts/screen'
import { statusLabel } from '../../parts/task'
import { tildePath } from '../../parts/place'
import { onCommand, shellAction } from '../../shell/actions'
import { act, useLatest } from '../../shell/data'
import { type NewTask, useFloatPlace } from '../../shell/float'
import { go, peekRoute, taskRoute, type Route, type ScreenProps } from '../../shell/nav'
import { pushUndo } from '../../shell/undo'
import { useWorkspace } from '../../shell/workspace'
import { useSettings } from '../settings/useSettings'
import { FolderDialogs, type FolderDialog, type FolderOps } from './dialogs'
import { containerKey, isOpen, locOf, Model, type Dir, type Entry, type Loc, type Place } from './model'
import { type CellDrop, entryDrag, IconsView, ListView, onKeys, type Drag, type DropTarget } from './views'

const TASKS_LIMIT = 2000
const VIEW_KEY = 'tting-task-manager.explorer.view'
type ViewMode = 'icons' | 'list'

function storedView(): ViewMode {
  try {
    return localStorage.getItem(VIEW_KEY) === 'list' ? 'list' : 'icons'
  } catch {
    return 'icons'
  }
}

const routeOf = (l: Loc): Route => ({ screen: 'explorer', ...(l.folder ? { key: l.folder } : {}), ...(l.view === 'folder' ? {} : { tab: l.view }) })

type Confirm = { title: string; body?: string; label: string; run: () => void }
type MenuAt = { x: number; y: number; entry: Entry | null }

export default function ExplorerScreen({ route, active }: ScreenProps) {
  const t = useT()
  const workspace = useWorkspace()
  const tree = useLatest('folders.tree', {}, { active, scopes: ['folders', 'projects'] })
  const tasks = useLatest('app.tasks', { limit: TASKS_LIMIT }, { active, scopes: ['tasks'] })
  const projectList = useLatest('projects.list', {}, { active, scopes: ['projects'] })
  const paths = useSettings().data?.paths
  const [mode, setMode] = React.useState<ViewMode>(storedView)
  const [selected, setSelected] = React.useState<string | null>(null)
  const [menu, setMenu] = React.useState<MenuAt | null>(null)
  const [dialog, setDialog] = React.useState<FolderDialog | null>(null)
  const [confirm, setConfirm] = React.useState<Confirm | null>(null)
  const cellDrop = React.useRef<CellDrop | null>(null)
  const landing = React.useRef<(d: PaneDrag, at: DragPoint) => { key: string; land: () => void } | null>(() => null)
  const { ref: dropArea, zone: over } = usePaneDrop<HTMLDivElement>(
    true,
    (_key, d, at) => landing.current(d, at)?.land(),
    (at, d) => landing.current(d, at)?.key ?? null,
  )
  const [deleting, setDeleting] = React.useState<Item | null>(null)
  const merge = useMerge()
  const { kinds: live, waits } = useLive(active)

  const m = React.useMemo(
    () => (tree.data && tasks.data ? new Model(tree.data, tasks.data.items.filter((i) => i.kind === 'task'), waits) : null),
    [tree.data, tasks.data, waits],
  )
  const loc = React.useMemo(() => (m ? m.resolve(locOf(route)) : locOf(route)), [m, route])
  const projects = React.useMemo(
    () => new Map<string, ProjectInfo>((projectList.data?.items ?? []).flatMap((w) => w.projects.map((p) => [p.ref, p] as const))),
    [projectList.data],
  )
  const locKey = `${loc.view}:${loc.folder ?? ''}`
  React.useEffect(() => setSelected(null), [locKey])
  const mover = React.useRef<(dir: Dir) => string | null>(() => null)
  const body = React.useRef<HTMLDivElement>(null)
  const ready = !!m
  // 폴더를 열고 닫은 뒤에도 키가 이 화면에 듣게 한다 (입력칸 · 창에 있는 초점은 건드리지 않는다)
  React.useEffect(() => {
    const el = body.current
    const at = document.activeElement
    if (active && el && (at === document.body || at === null || el.contains(at))) el.focus()
  }, [locKey, active, ready])

  // 셸의 「할 일 합치기」를 이 화면이 보일 때 여기서 받는다 (보관함은 받지 않는다).
  // 셸이 다른 화면으로 옮기면서 보낸 명령은 받지 않고 그 화면에 넘긴다.
  const takes = active && ready && loc.view !== 'archive'
  const startMerge = merge.start
  React.useEffect(() => {
    if (!takes) return
    return onCommand((c) => {
      if (peekRoute().screen !== 'explorer' || c !== 'merge') return false
      startMerge()
      return true
    })
  }, [takes])
  React.useEffect(() => {
    if (loc.view === 'archive') merge.stop()
  }, [loc.view])

  // 아래에 떠 있는 입력으로 적은 할 일은 보고 있는 폴더(그 project)에 들어간다 (보관함에서는 그냥 만든다)
  const createRef = React.useRef<(d: NewTask) => Promise<Item | undefined>>(() => Promise.resolve(undefined))
  const here = active && m && loc.view !== 'archive' ? { label: (loc.folder && m.byId.get(loc.folder)?.name) || '', project: m.newTaskAt(loc).project } : null
  useFloatPlace(here && { ...here, create: (d) => createRef.current(d) })

  const imported = tree.data?.imported
  React.useEffect(() => {
    if (imported) toast(t('explorer.imported', { n: imported }), { level: 'ok' })
  }, [imported, t])

  const pickMode = (v: ViewMode) => {
    setMode(v)
    try {
      localStorage.setItem(VIEW_KEY, v)
    } catch {
      /* 이번 실행에만 쓴다 */
    }
  }

  const reload = React.useCallback(() => {
    tree.reload()
    tasks.reload()
  }, [tree.reload, tasks.reload])

  /** 동작 하나: 성공하면 다시 읽고 되돌리기 토스트를 띄운다 */
  const done = (ok: unknown, label: string, undo?: () => Promise<unknown>): unknown => {
    reload()
    if (ok === undefined) return undefined
    if (undo) pushUndo(label, async () => (await undo(), reload(), true))
    else toast(label, { level: 'ok' })
    return ok
  }

  if (tree.error || tasks.error)
    return (
      <TaskScreen title={t('shell.view_explorer')}>
        <div className="px-screen-x py-4">
          <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tree.error ?? tasks.error}
          </ErrorLine>
        </div>
      </TaskScreen>
    )
  if (!m)
    return (
      <TaskScreen title={t('shell.view_explorer')}>
        <SkeletonList className="px-screen-x py-4" rows={6} />
      </TaskScreen>
    )

  const entries = m.entries(loc)
  const name = (f: FolderRow) => f.name
  const titleOf = (task: Item) => task.title ?? t('explorer.untitled')
  const setStatus = (task: Item, status: TaskStatus) => act('app.move', { ref: task.ref, status })

  const moveFolder = async (f: FolderRow, to: Place) => {
    if (f.parent_id === to) return
    const prev = f.parent_id
    const ok = await act('folders.move', { id: f.id, parent_id: to })
    done(ok, to ? t('explorer.done_moved', { name: m.byId.get(to)?.name ?? '' }) : t('explorer.done_moved_top'), () => act('folders.move', { id: f.id, parent_id: prev }))
  }
  const placeTask = async (task: Item, to: Place) => {
    if (m.placeOf(task) === to && (to === null || m.linkOf(task) === to)) return
    const prev = m.linkOf(task)
    const project = task.project
    const ok = await act('folders.place', { ref: task.ref, folder_id: to })
    done(ok, to ? t('explorer.done_moved', { name: m.byId.get(to)?.name ?? '' }) : t('explorer.done_moved_top'), async () => {
      await act('folders.place', { ref: task.ref, folder_id: prev })
      if (!prev && project) await act('app.update', { ref: task.ref, project })
    })
  }
  const closeTask = async (task: Item, how: 'finish' | 'cancel') => {
    const prev = task.status ?? 'todo'
    const ok = how === 'finish' ? await act('app.finish', { ref: task.ref }) : await setStatus(task, 'canceled')
    done(ok, how === 'finish' ? t('explorer.done_finished') : t('explorer.done_canceled'), () => setStatus(task, prev))
  }
  const startTask = async (task: Item) => {
    if (m.isGrouped(task)) return
    const prev = task.status ?? 'todo'
    done(await setStatus(task, 'in_progress'), t('common.moved', { status: statusLabel('in_progress') }), () => setStatus(task, prev))
  }
  const restoreTask = async (task: Item) => {
    const prev = task.status ?? 'done'
    const ok = await setStatus(task, 'todo')
    if (ok !== undefined) await act('folders.restore_task', { ref: task.ref })
    done(ok, t('explorer.done_restored', { name: titleOf(task) }), () => setStatus(task, prev))
  }
  const archiveFolder = (f: FolderRow) => {
    const open = m.tasksUnder(f.id).filter(isOpen)
    const run = async () => {
      for (const task of open) if ((await setStatus(task, 'canceled')) === undefined) return void reload()
      const ok = await act('folders.archive', { id: f.id, archived: true })
      done(ok, t('explorer.done_archived', { name: name(f) }), async () => {
        await act('folders.archive', { id: f.id, archived: false })
        for (const task of open) await setStatus(task, task.status ?? 'todo')
      })
    }
    if (open.length) setConfirm({ title: t('explorer.confirm_archive_title'), body: t('explorer.confirm_archive_body', { n: open.length }), label: t('explorer.menu_archive'), run: () => void run() })
    else void run()
  }
  const restoreFolder = async (f: FolderRow) => {
    const ok = await act('folders.archive', { id: f.id, archived: false })
    done(ok, t('explorer.done_restored', { name: name(f) }), () => act('folders.archive', { id: f.id, archived: true }))
  }
  const deleteFolder = (f: FolderRow) =>
    setConfirm({
      title: t('explorer.confirm_delete_folder'),
      body: t('explorer.confirm_delete_folder_body'),
      label: t('common.delete'),
      run: () => void act('folders.delete', { id: f.id }).then(reload),
    })
  const renameProject = async (f: FolderRow, next: string) => {
    if (!f.project || next === f.name) return true
    const ok = await act('projects.rename', { project: f.project, name: next })
    return done(ok, t('explorer.done_renamed', { name: next }), ok ? () => act('projects.rename', { project: ok.ref, name: f.name }) : undefined)
  }
  const deleteProject = (f: FolderRow) => {
    const project = f.project
    if (!project) return
    const trash = paths ? `${tildePath(paths.workspace, paths.home)}/${tree.data?.workspace ?? ''}/.trash` : '.trash'
    setConfirm({
      title: t('explorer.confirm_delete_project', { name: name(f) }),
      body: t('explorer.confirm_delete_project_body', { path: trash }),
      label: t('common.delete'),
      run: () => void act('projects.delete', { project }).then((ok) => (reload(), ok && toast(t('explorer.project_deleted', { name: name(f) }), { level: 'ok' }))),
    })
  }

  const kindFor = async (kind: string, fresh: string | null, emoji: string | null) =>
    fresh ? (await act('folders.kind_create', { name: fresh, emoji: emoji ?? '📁' }))?.id : kind
  const ops: FolderOps = {
    create: async (parent, kind, folderName, emoji, fresh) => {
      const k = await kindFor(kind, fresh, emoji)
      if (!k) return undefined
      const made = await act('folders.create', { parent_id: parent, kind: k, name: folderName, emoji: fresh ? null : emoji })
      return done(made, t('explorer.done_created', { name: folderName }), made ? () => act('folders.delete', { id: made.id }) : undefined)
    },
    renameProject,
    rename: async (f, next) => {
      if (next === f.name) return true
      const ok = await act('folders.update', { id: f.id, name: next })
      return done(ok, t('explorer.done_renamed', { name: next }), () => act('folders.update', { id: f.id, name: f.name }))
    },
    setKind: async (f, kind, fresh) => {
      const k = await kindFor(kind, fresh, null)
      if (!k) return undefined
      const ok = await act('folders.update', { id: f.id, kind: k })
      return done(ok, t('explorer.done_changed', { name: name(f) }), () => act('folders.update', { id: f.id, kind: f.kind }))
    },
    setEmoji: async (f, emoji) => {
      const ok = await act('folders.update', { id: f.id, emoji })
      return done(ok, t('explorer.done_changed', { name: name(f) }), () => act('folders.update', { id: f.id, emoji: f.emoji }))
    },
  }

  const open = (e: Entry) => {
    if (e.type === 'task') go(taskRoute(e.task.ref))
    else if (e.type === 'group') go(routeOf({ folder: loc.folder, view: 'active' }))
    else if (e.type === 'archive') go(routeOf({ folder: null, view: 'archive' }))
    else if (!e.folder.archived_at) go(routeOf({ folder: e.folder.id, view: 'folder' }))
  }
  const up = () => {
    if (loc.view !== 'folder') go(routeOf({ folder: loc.folder, view: 'folder' }))
    else if (loc.folder) go(routeOf({ folder: m.byId.get(loc.folder)?.parent_id ?? null, view: 'folder' }))
  }

  const taskOf = (d: Drag) => (d.type === 'task' ? m.tasks.find((x) => x.id === d.id) : undefined)
  const folderOf = (d: Drag) => (d.type === 'folder' ? m.byId.get(d.id) : undefined)
  const intoPlace = (to: Place): DropTarget => ({
    accepts: (d) => {
      const f = folderOf(d)
      return f ? f.kind !== 'project' && !(to !== null && m.subtree(f.id).has(to)) && f.parent_id !== to : !!taskOf(d)
    },
    drop: (d) => {
      const f = folderOf(d)
      const task = taskOf(d)
      if (f) void moveFolder(f, to)
      else if (task) void placeTask(task, to)
    },
  })
  const targetOf = (e: Entry): DropTarget | null => {
    if (e.type === 'folder') return e.folder.archived_at ? null : intoPlace(e.folder.id)
    if (e.type === 'group')
      return {
        accepts: (d) => {
          const task = taskOf(d)
          return !!task && !m.isGrouped(task)
        },
        drop: (d) => {
          const task = taskOf(d)
          if (task) void startTask(task)
        },
      }
    if (e.type === 'archive')
      return {
        accepts: (d) => (d.type === 'task' ? !!taskOf(d) : folderOf(d)?.kind !== 'project' && !!folderOf(d)),
        drop: (d) => {
          const f = folderOf(d)
          const task = taskOf(d)
          if (f) archiveFolder(f)
          else if (task) void closeTask(task, 'finish')
        },
      }
    return null
  }
  const CRUMB = 'crumb:'
  const targetAt = (key: string): DropTarget | null => {
    if (key.startsWith(CRUMB)) return intoPlace(key === `${CRUMB}top` ? null : key.slice(CRUMB.length))
    const e = entries.find((x) => x.key === key)
    return e ? targetOf(e) : null
  }
  landing.current = (drag, at) => {
    const d = entryDrag(drag)
    if (!d) return null
    const under = document.elementFromPoint(at.x, at.y)
    const key = under?.closest<HTMLElement>('[data-drop-key]')?.dataset.dropKey
    const target = key ? targetAt(key) : null
    if (key && target?.accepts(d)) return { key, land: () => target.drop(d) }
    const land = under && body.current?.contains(under) ? cellDrop.current?.(d, at) : null
    return land ? { key: 'cell', land } : null
  }

  const path = m.path(loc.folder)
  const crumbs: Crumb[] = [
    { key: 'top', label: tree.data?.workspace ?? workspace ?? '', onClick: () => go(routeOf({ folder: null, view: 'folder' })) },
    ...path.map((f) => ({ key: f.id, label: f.name, onClick: () => go(routeOf({ folder: f.id, view: 'folder' })) })),
  ].map((c) => ({ ...c, drop: { key: `${CRUMB}${c.key}`, over: over === `${CRUMB}${c.key}` } }))
  if (loc.view === 'active') crumbs.push({ key: 'active', label: t('explorer.active'), onClick: () => {} })
  if (loc.view === 'archive') crumbs.push({ key: 'archive', label: t('explorer.archive'), onClick: () => {} })

  const canCreate = loc.view === 'folder'
  const canAdd = loc.view !== 'archive'
  /** 이 자리에 할 일을 만든다: 보고 있는 폴더와 그 project 로 */
  const createHere = async (draft: NewTask) => {
    const to = m.newTaskAt(loc, draft.project)
    const { project: _picked, ...rest } = draft
    const item = await act('app.capture', { kind: 'task', status: 'todo', ...rest, ...(to.project ? { project: to.project } : {}), workspace: tree.data?.workspace })
    if (!item) return undefined
    if (to.folder) await act('folders.place', { ref: item.ref, folder_id: to.folder })
    reload()
    if (to.here) setSelected(`task:${item.id}`)
    return item
  }
  createRef.current = createHere
  const atTop = canCreate && loc.folder === null
  const openMenu = (e: React.MouseEvent, entry: Entry | null) => {
    e.preventDefault()
    e.stopPropagation()
    if (entry) setSelected(entry.key)
    if (entry || canAdd) setMenu({ x: e.clientX, y: e.clientY, entry })
  }
  const setCell = (entry: string, x: number, y: number) => void act('folders.cell', { container: containerKey(loc), entry, x, y }).then(reload)

  const shared = {
    m,
    loc,
    entries,
    archived: m.archive().tasks.length,
    picking: merge.on ? { has: (ref: string) => merge.picked.includes(ref), toggle: merge.toggle } : null,
    onStopPicking: merge.stop,
    projects,
    live,
    selected,
    over,
    onSelect: setSelected,
    onOpen: open,
    onUp: up,
    onMenu: openMenu,
    onRename: (f: FolderRow) => !f.archived_at && setDialog({ kind: f.kind === 'project' ? 'rename_project' : 'rename', folder: f }),
    onArchive: (e: Entry) => {
      if (loc.view === 'archive') return
      if (e.type === 'task') void closeTask(e.task, 'finish')
      else if (e.type === 'folder' && e.folder.kind !== 'project') archiveFolder(e.folder)
    },
    mover,
  }

  return (
    <TaskScreen
      ref={dropArea}
      data-explorer={containerKey(loc)}
      data-explorer-view={loc.view}
      title={t('shell.view_explorer')}
      lead={<Crumbs aria-label={t('explorer.path')} moreLabel={t('explorer.path_more')} items={crumbs} />}
      actions={
        <>
          <Segmented<ViewMode>
            aria-label={t('explorer.view')}
            value={mode}
            onChange={pickMode}
            options={[
              { value: 'icons', label: t('explorer.view_icons') },
              { value: 'list', label: t('explorer.view_list') },
            ]}
          />
          <Button disabled={!canCreate} aria-label={t('explorer.new_folder')} onClick={() => setDialog({ kind: 'new', parent: loc.folder })} data-testid="new-folder">
            <FolderPlus />
            <span className={HEAD_LABEL}>{t('explorer.new_folder')}</span>
          </Button>
          {atTop ? (
            <Button aria-label={t('explorer.new_project')} onClick={() => shellAction('new_project')} data-testid="new-project">
              <FolderGit2 />
              <span className={HEAD_LABEL}>{t('explorer.new_project')}</span>
            </Button>
          ) : null}
        </>
      }
    >
      {atTop && projectList.data && projects.size === 0 ? (
        <div className="px-screen-x pt-3">
          <Banner
            title={t('explorer.no_project_title')}
            actions={
              <Button size="sm" onClick={() => shellAction('new_project')}>
                {t('explorer.new_project')}
              </Button>
            }
          >
            {t('explorer.no_project_desc')}
          </Banner>
        </div>
      ) : null}
      {merge.on ? (
        <div className="px-screen-x pt-3" data-testid="explorer-merge">
          <MergeBar m={merge} items={m.tasks.filter(isOpen)} onDone={reload} />
        </div>
      ) : null}
      <div ref={body} tabIndex={-1} className="min-h-0 flex-1 overflow-auto pb-float-clear outline-none" data-tour="explorer" onContextMenu={(e) => (merge.on ? e.preventDefault() : openMenu(e, null))} onKeyDown={(e) => onKeys(e, shared)}>
        {entries.length === 0 ? (
          <EmptyState
            icon={<FolderOpen />}
            title={loc.view === 'archive' ? t('explorer.archive_empty') : loc.view === 'active' ? t('explorer.empty_active') : t('explorer.empty')}
            description={loc.view === 'archive' ? t('explorer.archive_empty_desc') : loc.view === 'folder' ? t('explorer.empty_desc') : undefined}
          />
        ) : mode === 'list' ? (
          <ListView {...shared} />
        ) : (
          <IconsView {...shared} saved={tree.data?.cells ?? []} onCell={setCell} cellDrop={cellDrop} />
        )}
      </div>
      {menu ? (
        <PointMenu at={menu} onClose={() => setMenu(null)} data-explorer-menu>
          <EntryMenu
            entry={menu.entry}
            loc={loc}
            m={m}
            onOpen={open}
            onNew={canCreate ? () => setDialog({ kind: 'new', parent: loc.folder }) : undefined}
            // 메뉴가 닫히며 초점을 되돌린 뒤에 아래 입력에 커서를 둔다
            onNewTask={() => window.setTimeout(() => shellAction('new_task'))}
            onMerge={merge.start}
            onNewProject={atTop ? () => shellAction('new_project') : undefined}
            project={menu.entry?.type === 'folder' && menu.entry.folder.project ? projects.get(menu.entry.folder.project) : undefined}
            onReveal={(p) => void revealPath(p.work_dir)}
            onRetry={(p) => void act('projects.sync', { project: p.ref }).then(() => projectList.reload())}
            onDeleteProject={deleteProject}
            onDialog={setDialog}
            onTop={(e) => (e.type === 'folder' ? void moveFolder(e.folder, null) : e.type === 'task' ? void placeTask(e.task, null) : undefined)}
            onArchiveFolder={archiveFolder}
            onClose={(task, how) => void closeTask(task, how)}
            onRestore={(e) => (e.type === 'folder' ? void restoreFolder(e.folder) : e.type === 'task' ? void restoreTask(e.task) : undefined)}
            onDelete={(e) => (e.type === 'folder' ? deleteFolder(e.folder) : e.type === 'task' ? setDeleting(e.task) : undefined)}
          />
        </PointMenu>
      ) : null}
      <FolderDialogs dialog={dialog} m={m} ops={ops} projects={projects} onClose={() => setDialog(null)} />
      <DeleteTaskDialog item={deleting} onClose={() => setDeleting(null)} onDeleted={reload} />
      {confirm ? (
        <AlertDialog
          open
          onOpenChange={(o) => !o && setConfirm(null)}
          title={confirm.title}
          description={confirm.body}
          confirmLabel={confirm.label}
          cancelLabel={t('common.cancel')}
          danger
          onConfirm={() => (confirm.run(), setConfirm(null))}
        />
      ) : null}
    </TaskScreen>
  )
}

function EntryMenu({
  entry,
  loc,
  m,
  onOpen,
  onNew,
  onNewTask,
  onMerge,
  onNewProject,
  project,
  onReveal,
  onRetry,
  onDeleteProject,
  onDialog,
  onTop,
  onArchiveFolder,
  onClose,
  onRestore,
  onDelete,
}: {
  entry: Entry | null
  loc: Loc
  m: Model
  onOpen: (e: Entry) => void
  onNew?: () => void
  onNewTask: () => void
  onMerge: () => void
  onNewProject?: () => void
  /** 고른 것이 project 폴더일 때 그 project */
  project?: ProjectInfo
  onReveal: (p: ProjectInfo) => void
  onRetry: (p: ProjectInfo) => void
  onDeleteProject: (f: FolderRow) => void
  onDialog: (d: FolderDialog) => void
  onTop: (e: Entry) => void
  onArchiveFolder: (f: FolderRow) => void
  onClose: (task: Item, how: 'finish' | 'cancel') => void
  onRestore: (e: Entry) => void
  onDelete: (e: Entry) => void
}) {
  const t = useT()
  if (!entry)
    return (
      <>
        <MenuItem onSelect={onNewTask}>
          <Plus />
          {t('shell.new_task')}
        </MenuItem>
        {onNew ? (
          <MenuItem onSelect={onNew}>
            <FolderPlus />
            {t('explorer.new_folder')}
          </MenuItem>
        ) : null}
        {onNewProject ? (
          <MenuItem onSelect={onNewProject}>
            <FolderGit2 />
            {t('explorer.new_project')}
          </MenuItem>
        ) : null}
        <MenuSeparator />
        <MenuItem onSelect={onMerge}>
          <SquaresUnite />
          {t('shell.merge_tasks')}
        </MenuItem>
      </>
    )
  if (loc.view === 'archive')
    return (
      <>
        {entry.type === 'task' ? <MenuItem onSelect={() => onOpen(entry)}>{t('explorer.menu_open')}</MenuItem> : null}
        <MenuItem onSelect={() => onRestore(entry)}>{t('explorer.menu_restore')}</MenuItem>
        <MenuSeparator />
        <MenuItem danger onSelect={() => onDelete(entry)}>
          {t('explorer.menu_delete')}
        </MenuItem>
      </>
    )
  if (entry.type === 'task') {
    const task = entry.task
    return (
      <>
        <MenuItem onSelect={() => onOpen(entry)}>{t('explorer.menu_open')}</MenuItem>
        <MenuSeparator />
        {m.placeOf(task) !== null ? <MenuItem onSelect={() => onTop(entry)}>{t('explorer.menu_to_top')}</MenuItem> : null}
        <MenuItem onSelect={() => onClose(task, 'finish')}>{t('explorer.menu_finish')}</MenuItem>
        <MenuItem danger onSelect={() => onClose(task, 'cancel')}>
          {t('explorer.menu_cancel')}
        </MenuItem>
      </>
    )
  }
  if (entry.type !== 'folder') return <MenuItem onSelect={() => onOpen(entry)}>{t('explorer.menu_open')}</MenuItem>
  const f = entry.folder
  const isProject = f.kind === 'project'
  return (
    <>
      <MenuItem onSelect={() => onOpen(entry)}>{t('explorer.menu_open')}</MenuItem>
      <MenuItem onSelect={() => onDialog({ kind: 'new', parent: f.id })}>{t('explorer.new_folder')}</MenuItem>
      <MenuSeparator />
      <MenuItem onSelect={() => onDialog({ kind: isProject ? 'rename_project' : 'rename', folder: f })}>{t('explorer.menu_rename')}</MenuItem>
      <MenuItem onSelect={() => onDialog({ kind: 'emoji', folder: f })}>{t('explorer.menu_emoji')}</MenuItem>
      {isProject ? null : <MenuItem onSelect={() => onDialog({ kind: 'kind', folder: f })}>{t('explorer.menu_kind')}</MenuItem>}
      <MenuItem onSelect={() => onDialog({ kind: 'info', folder: f })}>{t('explorer.menu_info')}</MenuItem>
      {isProject ? (
        <>
          {project ? <MenuItem onSelect={() => onReveal(project)}>{t('explorer.menu_reveal')}</MenuItem> : null}
          {project && (project.state === 'failed' || project.state === 'missing') ? <MenuItem onSelect={() => onRetry(project)}>{t('explorer.menu_retry')}</MenuItem> : null}
          <MenuSeparator />
          <MenuItem danger onSelect={() => onDeleteProject(f)}>
            {t('explorer.menu_delete_project')}
          </MenuItem>
        </>
      ) : (
        <>
          <MenuSeparator />
          {f.parent_id ? <MenuItem onSelect={() => onTop(entry)}>{t('explorer.menu_to_top')}</MenuItem> : null}
          <MenuItem danger onSelect={() => onArchiveFolder(f)}>
            {t('explorer.menu_archive')}
          </MenuItem>
        </>
      )}
    </>
  )
}
