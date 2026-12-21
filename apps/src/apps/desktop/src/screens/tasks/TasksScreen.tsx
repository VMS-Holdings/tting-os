// 할 일: 한 줄에 제목 · 개수 · 거르기(상태 · 주제 · 담당자 · 기한 · 프로젝트 · 검색) · 보기 전환과 공통 단추, 그 아래 보기 자리 `tasks.view`.
// 내장 보드 · 목록도 플러그인 보기 칸으로 그린다 (04 §5-2).
import {
  Button,
  EmptyState,
  ErrorLine,
  FilterChip,
  Input,
  Menu,
  MenuContent,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSub,
  MenuSubContent,
  MenuSubTrigger,
  MenuTrigger,
  Segmented,
  SkeletonList,
  cn,
  toast,
  usePaneDrop,
} from '@tting-task-manager/ui'
import { ChevronDown, Folder, KanbanSquare, ListChecks, ListFilter, Puzzle, Search } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { type Item, TASK_STATUSES, type PluginView, type TaskStatus } from '../../api-types'
import { localDay, useT } from '../../i18n'
import { useLive } from '../../parts/live'
import { belongsTo, usePeople } from '../../parts/people'
import { PLUGIN_TASK, usePluginDrag } from '../../parts/plugin-drag'
import { PluginFrame } from '../../parts/plugin-frame'
import { TaskScreen } from '../../parts/screen'
import { planMove } from '../../parts/shown-status'
import { movedText, StatusName, statusLabel } from '../../parts/task'
import { projectOf, topicOf } from '../../parts/task-source'
import { slotChoices, ViewChooser } from '../../parts/view-chooser'
import { useWaitingCommand } from '../../shell/actions'
import { act, useLatest } from '../../shell/data'
import { BOARD_VIEW, go, type ScreenProps } from '../../shell/nav'
import { pushUndo } from '../../shell/undo'
import { useShownTab } from '../../shell/usage'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from '../plugins/model'
import { TaskGuide } from './TaskGuide'
import { DUE_FILTERS, dueFilterOf, dueMatches, type DueFilter, inTab, matchTasks, REQUESTS, tabOf, visibleTasks, type TaskTab } from './filter'

const SLOT = 'tasks.view'
const VIEW_KEY = 'tting-task-manager.tasks.view'
const LIST = 'window.list'
const BOARD = BOARD_VIEW
const ALL = 'all'
const TOPIC_MAX = 12

function storedView(): string {
  try {
    const v = localStorage.getItem(VIEW_KEY)
    return v === 'list' ? LIST : v && v !== 'board' ? v : BOARD
  } catch {
    return BOARD
  }
}

function viewIcon(v: PluginView) {
  if (v.key === LIST || v.icon === 'list') return <ListChecks data-testid="view-list" />
  if (v.key === BOARD || v.icon === 'board') return <KanbanSquare data-testid="view-board" />
  return v.icon === 'folder' ? <Folder data-testid={`view-${v.key}`} /> : <Puzzle data-testid={`view-${v.key}`} />
}

export default function TasksScreen({ route, active }: ScreenProps) {
  const t = useT()
  const requests = route.tab === REQUESTS
  const tasks = useLatest('app.tasks', requests ? { requests } : {}, { active, scopes: ['tasks'] })
  const views = useLatest('plugins.views', { slot: SLOT }, { active, scopes: ['plugins'] })
  const tabs = React.useMemo(() => slotTabs(views.data), [views.data])
  const [picked, setView] = React.useState<string>(storedView)
  const workspace = useWorkspace()
  const [tab, setTab] = React.useState<TaskTab>(ALL)
  const [topic, setTopic] = React.useState<string | null>(null)
  const [assignee, setAssignee] = React.useState<string | null>(null)
  const [due, setDue] = React.useState<DueFilter | null>(null)
  const [project, setProject] = React.useState<string | null>(null)
  const [q, setQ] = React.useState('')
  const drag = usePluginDrag()
  const { waits } = useLive(active)
  const people = usePeople()
  const me = people.find((p) => p.me)?.handle ?? null

  React.useEffect(() => {
    try {
      localStorage.setItem(VIEW_KEY, picked)
    } catch {
      /* 못 저장해도 이번 실행에는 쓴다 */
    }
  }, [picked])
  React.useEffect(() => {
    if (route.key) setView(route.key)
  }, [route.key])
  // 합치기는 내장 보기만 안다
  const merging = useWaitingCommand() === 'merge'
  React.useEffect(() => {
    if (merging) setView((v) => (v.startsWith('window.') ? v : BOARD))
  }, [merging])

  const options = tabs.length ? tabs.map((x) => x.tab) : FALLBACK_TABS(t)
  // 요청 거르기는 내장 보기만 안다
  const want = requests && !picked.startsWith('window.') ? LIST : picked
  const view = options.find((v) => v.key === want) ?? tabs.find((x) => x.base.key === want)?.tab ?? options[0]!

  const all = React.useMemo(() => visibleTasks(tasks.data?.items ?? []), [tasks.data])
  const topics = React.useMemo(() => {
    const m = new Map<string, number>()
    for (const i of all) {
      const tp = topicOf(i)
      if (tp) m.set(tp, (m.get(tp) ?? 0) + 1)
    }
    return [...m.entries()].sort((a, b) => b[1] - a[1])
  }, [all])

  // 자료가 있는 거르기만 보인다: 담당자는 할 일을 가진 사람이 둘 이상일 때, 기한 · 프로젝트는 그 값이 있을 때
  const owners = React.useMemo(() => people.map((p) => ({ ...p, n: all.filter((i) => belongsTo(i, p.handle, me)).length })).filter((p) => p.n > 0), [people, all, me])
  const dues = React.useMemo(() => {
    const today = localDay()
    return DUE_FILTERS.map((d) => ({ id: d, n: all.filter((i) => dueMatches(i, d, today)).length }))
  }, [all])
  const projects = React.useMemo(() => {
    const m = new Map<string, number>()
    for (const i of all) {
      const p = projectOf(i)
      if (p) m.set(p, (m.get(p) ?? 0) + 1)
    }
    return [...m.entries()].sort((a, b) => b[1] - a[1])
  }, [all])

  const any = { value: ALL, label: t('tasks.all') }
  const more: Filter[] = [
    ...(owners.length > 1
      ? [{ id: 'assignee', label: t('tasks.assignee'), value: assignee ?? ALL, onChange: (v: string) => setAssignee(v === ALL ? null : v), options: [any, ...owners.map((p) => ({ value: p.handle, label: p.me ? t('tasks.assignee_me') : p.name, count: p.n }))] }]
      : []),
    ...(dues.some((d) => d.id !== 'none' && d.n > 0)
      ? [{ id: 'due', label: t('tasks.due'), value: due ?? ALL, onChange: (v: string) => setDue(dueFilterOf(v)), options: [any, ...dues.map((d) => ({ value: d.id as string, label: t(`tasks.due_filter_${d.id}`), count: d.n }))] }]
      : []),
    ...(projects.length
      ? [{ id: 'project', label: t('tasks.project'), value: project ?? ALL, onChange: (v: string) => setProject(v === ALL ? null : v), options: [any, ...projects.map(([p, n]) => ({ value: p, label: p, count: n }))] }]
      : []),
  ]

  const needle = q.trim().toLowerCase()
  const base = matchTasks(all, { q, topic, assignee, me, due, project })
  const countOf = (s: TaskStatus) => inTab(base, s, waits).length
  useShownTab('tasks', view.key.startsWith('window.') ? view.key.slice('window.'.length) : 'plugin')
  const shownCount = tab === ALL ? base.length : countOf(tab)
  const filtered = !!topic || !!assignee || !!due || !!project || !!needle || requests || tab !== ALL
  const context = React.useMemo(
    () => ({ workspace, q: needle, status: tab, topic, requests, assignee, me, due, project }),
    [workspace, needle, tab, topic, requests, assignee, me, due, project],
  )
  const showAll = () => go({ screen: 'tasks' })
  const clear = () => (setTab(ALL), setTopic(null), setAssignee(null), setDue(null), setProject(null), setQ(''))
  React.useEffect(() => {
    if (requests) clear()
  }, [requests])
  const pickView = (key: string) => {
    setView(key)
    if (requests && !key.startsWith('window.')) showAll()
  }
  const swappable = slotChoices(tabs)
  const choose = (base: string, use: string) =>
    void act('plugins.choose_view', { slot: SLOT, view: base, use: use === base ? null : use }).then((r) => r !== undefined && views.reload())
  // 보드는 칸이 놓을 곳이다. 그 밖의 보기에서 끄는 동안만 상태별 놓을 곳을 보인다
  const dropping = !!drag?.ref && view.key !== BOARD

  return (
    <TaskScreen
      data-tasks-bar
      title={t('tasks.title')}
      description={tasks.data ? <span data-testid="tasks-count">{t('tasks.count', { n: shownCount })}</span> : undefined}
      lead={
        dropping ? (
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            {TASK_STATUSES.map((s) => (
              <StatusDrop key={s} status={s} item={all.find((i) => i.ref === drag?.ref)} waits={!!drag?.ref && waits.has(drag.ref)} />
            ))}
          </div>
        ) : (
          <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden">
            <FilterMenu
              label={t('tasks.status')}
              value={tab}
              onChange={(v) => setTab(tabOf(v))}
              options={[
                { value: ALL, label: t('tasks.all'), count: base.length },
                ...TASK_STATUSES.map((s) => ({ value: s as string, label: <StatusName status={s} />, text: statusLabel(s), count: countOf(s) })),
              ]}
            />
            {topics.length ? (
              <FilterMenu
                label={t('tasks.topics')}
                value={topic ?? ALL}
                onChange={(v) => setTopic(v === ALL ? null : v)}
                options={[{ value: ALL, label: t('tasks.all') }, ...topics.slice(0, TOPIC_MAX).map(([tp, n]) => ({ value: tp, label: tp, count: n }))]}
              />
            ) : null}
            {more.length ? (
              <>
                <span className="hidden shrink-0 items-center gap-1.5 @7xl/head:flex">
                  {more.map((f) => (
                    <FilterMenu key={f.id} label={f.label} value={f.value} onChange={f.onChange} options={f.options} />
                  ))}
                </span>
                <span className="shrink-0 @7xl/head:hidden">
                  <MoreFilters label={t('tasks.filters')} filters={more} />
                </span>
              </>
            ) : null}
            <div className="max-w-field-sm min-w-28 flex-1 basis-28">
              <Input
                size="sm"
                icon={<Search />}
                value={q}
                onChange={(e) => setQ(e.target.value)}
                onKeyDown={(e) => e.key === 'Escape' && setQ('')}
                placeholder={t('tasks.search_placeholder')}
                aria-label={t('tasks.search_placeholder')}
              />
            </div>
            {requests ? (
              <FilterChip active count={all.length} onClick={showAll}>
                {t('today.requests')}
              </FilterChip>
            ) : null}
            {filtered ? (
              <Button size="sm" variant="ghost" className="shrink-0" onClick={() => (clear(), requests && showAll())}>
                {t('tasks.clear_filters')}
              </Button>
            ) : null}
          </div>
        )
      }
      actions={
        <>
        <span data-tour="tasks-views" className="inline-flex shrink-0">
          <Segmented<string> aria-label={t('tasks.view')} value={view.key} onChange={pickView} options={options.map((v) => ({ value: v.key, label: v.label, icon: viewIcon(v) }))} />
        </span>
        {swappable.length ? <ViewChooser rows={swappable} onChoose={choose} /> : null}
        </>
      }
    >
      {tasks.error ? (
        <div className="px-screen-x pt-3">
          <ErrorLine onRetry={tasks.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tasks.error}
          </ErrorLine>
        </div>
      ) : null}
      {tasks.data && !all.length && !requests ? <TaskGuide active={active} /> : <PluginViewFrame view={view} active={active} context={context} />}
    </TaskScreen>
  )
}

interface FilterOption {
  value: string
  label: React.ReactNode
  /** 단추에 적을 글 (label 이 글이 아닐 때) */
  text?: string
  count?: number
}

interface Filter {
  id: string
  label: string
  value: string
  onChange: (v: string) => void
  options: FilterOption[]
}

function FilterItems({ value, onChange, options }: Pick<Filter, 'value' | 'onChange' | 'options'>) {
  return (
    <MenuRadioGroup value={value} onValueChange={onChange}>
      {options.map((o) => (
        <MenuRadioItem key={o.value} value={o.value}>
          <span className="min-w-0 flex-1 truncate">{o.label}</span>
          {o.count !== undefined ? <span className="pl-3 text-meta tabular-nums text-ink2">{o.count}</span> : null}
        </MenuRadioItem>
      ))}
    </MenuRadioGroup>
  )
}

/** 거르기 하나: 단추에 지금 고른 값, 누르면 고르는 메뉴 */
function FilterMenu({ label, value, onChange, options }: Omit<Filter, 'id'>) {
  const on = options.find((o) => o.value === value && o.value !== ALL)
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={label} data-filter-on={on ? on.value : undefined} className={cn('shrink-0', on && 'bg-selected text-ink')}>
          {on ? (on.text ?? on.label) : label}
          <ChevronDown />
        </Button>
      </MenuTrigger>
      <MenuContent align="start">
        <FilterItems value={value} onChange={onChange} options={options} />
      </MenuContent>
    </Menu>
  )
}

/** 줄이 좁을 때: 담당자 · 기한 · 프로젝트를 단추 하나에 모은다 */
function MoreFilters({ label, filters }: { label: string; filters: Filter[] }) {
  const on = filters.filter((f) => f.value !== ALL).length
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={label} data-testid="more-filters" className={cn('shrink-0', on > 0 && 'bg-selected text-ink')}>
          <ListFilter />
          {label}
          {on > 0 ? <span className="tabular-nums">{on}</span> : null}
        </Button>
      </MenuTrigger>
      <MenuContent align="start">
        {filters.map((f) => (
          <MenuSub key={f.id}>
            <MenuSubTrigger>{f.label}</MenuSubTrigger>
            <MenuSubContent>
              <FilterItems value={f.value} onChange={f.onChange} options={f.options} />
            </MenuSubContent>
          </MenuSub>
        ))}
      </MenuContent>
    </Menu>
  )
}

/** 플러그인 칸에서 끌어 나온 할 일을 놓는 곳. 놓으면 그 플러그인 권한으로 옮긴다 */
function StatusDrop({ status, item, waits }: { status: TaskStatus; item?: Item; waits: boolean }) {
  const drag = usePluginDrag()
  // 바깥 플러그인은 브라우저의 끌어 놓기로, 내장 보기는 자리를 알려 주는 끌기로 온다
  const [dragged, setOver] = React.useState(false)
  const drop = async () => {
    setOver(false)
    if (!drag?.ref) return
    const { plugin, ref } = drag
    // 기다리는 할 일만 다르다: 이미 있는 「검토」에 놓아도 기다림이 끝나면 갈 곳을 말한다
    const plan = item && waits ? planMove(item.status, waits, status) : { save: true, held: false }
    if (!plan?.save) return void toast(movedText(plan ? status : (item?.status ?? 'todo'), true), { level: 'info' })
    const r = await act('plugins.host_call', { id: plugin, method: 'app.move', args: { ref, status } })
    if (r === undefined) return
    pushUndo(movedText(status, plan.held), () => act('plugins.host_call', { id: plugin, method: 'app.undo', args: { ref } }))
  }
  const { ref: place, zone } = usePaneDrop<HTMLDivElement>(true, () => void drop(), (_at, d) => (d.open.startsWith(PLUGIN_TASK) ? status : null))
  const over = dragged || zone !== null
  return (
    <div
      ref={place}
      data-drop-status={status}
      className={cn('flex h-7 min-w-0 flex-1 items-center justify-center rounded-sm px-2 text-meta text-ink outline-1 outline-dashed outline-line', over && 'bg-selected outline-ring')}
      onDragOver={(e) => {
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        if (!over) setOver(true)
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault()
        void drop()
      }}
    >
      <span className="truncate">
        <StatusName status={status} />
      </span>
    </div>
  )
}

const FALLBACK_TABS = (t: ReturnType<typeof useT>): PluginView[] => [
  { key: BOARD, plugin: 'window', id: 'board', builtin: true, label: t('tasks.board'), icon: 'board', order: 10, replaces: null },
  { key: LIST, plugin: 'window', id: 'list', builtin: true, label: t('tasks.list'), icon: 'list', order: 20, replaces: null },
]

/** 플러그인이 그리는 보기 칸 */
function PluginViewFrame({ view, active, context }: { view: PluginView; active: boolean; context: Record<string, unknown> }) {
  const t = useT()
  const frame = useLatest('plugins.frame', { id: view.plugin, view: view.id }, { active, scopes: ['plugins', 'settings'] })
  const route = React.useMemo(() => ({ screen: 'tasks', view: view.key }), [view.key])
  if (frame.error)
    return (
      <div className="px-screen-x py-4">
        <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>
          {frame.error}
        </ErrorLine>
      </div>
    )
  if (!frame.data) return <SkeletonList className="px-screen-x py-4" rows={6} />
  if (fixtureMode && !frame.data.builtin) return <EmptyState icon={<Puzzle />} title={view.label} description={t('plugins.frame_fixture')} />
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-plugin-view={view.key}>
      <PluginFrame key={frame.data.id} info={frame.data} active={active} route={route} context={context} />
    </div>
  )
}
