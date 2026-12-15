// 할 일: 한 줄에 개수 · 거르기(상태 · 주제 · 검색) · 보기 전환과 공통 단추, 그 아래 보기 자리 `tasks.view`.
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
  MenuTrigger,
  Segmented,
  SkeletonList,
  cn,
} from '@tting-os/ui'
import { ChevronDown, Folder, KanbanSquare, ListChecks, Puzzle, Search } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { TASK_STATUSES, type PluginView, type TaskStatus } from '../../api-types'
import { useT } from '../../i18n'
import { usePluginDrag } from '../../parts/plugin-drag'
import { PluginFrame } from '../../parts/plugin-frame'
import { ShellActions } from '../../parts/screen-header'
import { StatusName, statusLabel } from '../../parts/task'
import { ViewChooser } from '../../parts/view-chooser'
import { useWaitingCommand } from '../../shell/actions'
import { act, useLatest } from '../../shell/data'
import { BOARD_VIEW, go, type ScreenProps } from '../../shell/nav'
import { pushUndo } from '../../shell/undo'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from '../plugins/model'
import { matchTasks, REQUESTS, tabOf, topicOf, visibleTasks, type TaskTab } from './filter'

const SLOT = 'tasks.view'
const VIEW_KEY = 'tting-os.tasks.view'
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
  const [q, setQ] = React.useState('')
  const drag = usePluginDrag()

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

  const needle = q.trim().toLowerCase()
  const base = matchTasks(all, q, topic)
  const countOf = (s: TaskStatus) => base.filter((i) => i.status === s).length
  const shownCount = tab === ALL ? base.length : countOf(tab)
  const filtered = !!topic || !!needle || requests || tab !== ALL
  const context = React.useMemo(() => ({ workspace, q: needle, status: tab, topic, requests }), [workspace, needle, tab, topic, requests])
  const showAll = () => go({ screen: 'tasks' })
  React.useEffect(() => {
    if (requests) (setTab(ALL), setTopic(null), setQ(''))
  }, [requests])
  const pickView = (key: string) => {
    setView(key)
    if (requests && !key.startsWith('window.')) showAll()
  }
  const swappable = tabs.filter((x) => x.candidates.length > 0)
  // 보드는 칸이 놓을 곳이다. 그 밖의 보기에서 끄는 동안만 상태별 놓을 곳을 보인다
  const dropping = !!drag?.ref && view.key !== BOARD

  return (
    <div className="flex h-full min-h-0 flex-col">
      <header data-tasks-bar className="@container/head flex min-h-12 shrink-0 items-center gap-2 border-b border-line px-6 py-2">
        <h1 className="sr-only">{t('tasks.title')}</h1>
        {dropping ? (
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            {TASK_STATUSES.map((s) => (
              <StatusDrop key={s} status={s} />
            ))}
          </div>
        ) : (
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            <span data-testid="tasks-count" className="shrink-0 pr-1 text-meta tabular-nums text-ink2">
              {t('tasks.count', { n: shownCount })}
            </span>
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
            <div className="w-field-sm min-w-24 shrink">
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
              <Button size="sm" variant="ghost" className="shrink-0" onClick={() => (setTab(ALL), setTopic(null), setQ(''), requests && showAll())}>
                {t('tasks.clear_filters')}
              </Button>
            ) : null}
          </div>
        )}
        <span data-tour="tasks-views" className="inline-flex shrink-0">
          <Segmented<string> aria-label={t('tasks.view')} value={view.key} onChange={pickView} options={options.map((v) => ({ value: v.key, label: v.label, icon: viewIcon(v) }))} />
        </span>
        {swappable.length ? <ViewChooser slot={SLOT} rows={swappable} onDone={views.reload} /> : null}
        <ShellActions />
      </header>
      {tasks.error ? (
        <div className="px-6 pt-3">
          <ErrorLine onRetry={tasks.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tasks.error}
          </ErrorLine>
        </div>
      ) : null}
      <PluginViewFrame view={view} active={active} context={context} />
    </div>
  )
}

interface FilterOption {
  value: string
  label: React.ReactNode
  /** 단추에 적을 글 (label 이 글이 아닐 때) */
  text?: string
  count?: number
}

/** 거르기 하나: 단추에 지금 고른 값, 누르면 고르는 메뉴 */
function FilterMenu({ label, value, onChange, options }: { label: string; value: string; onChange: (v: string) => void; options: FilterOption[] }) {
  const on = options.find((o) => o.value === value && o.value !== ALL)
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={label} className={cn('shrink-0', on && 'bg-selected text-ink')}>
          {on ? (on.text ?? on.label) : label}
          <ChevronDown />
        </Button>
      </MenuTrigger>
      <MenuContent align="start">
        <MenuRadioGroup value={value} onValueChange={onChange}>
          {options.map((o) => (
            <MenuRadioItem key={o.value} value={o.value}>
              <span className="min-w-0 flex-1 truncate">{o.label}</span>
              {o.count !== undefined ? <span className="pl-3 text-meta tabular-nums text-ink2">{o.count}</span> : null}
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
      </MenuContent>
    </Menu>
  )
}

/** 플러그인 칸에서 끌어 나온 할 일을 놓는 곳. 놓으면 그 플러그인 권한으로 옮긴다 */
function StatusDrop({ status }: { status: TaskStatus }) {
  const t = useT()
  const drag = usePluginDrag()
  const [over, setOver] = React.useState(false)
  const drop = async () => {
    setOver(false)
    if (!drag?.ref) return
    const { plugin, ref } = drag
    const r = await act('plugins.host_call', { id: plugin, method: 'app.move', args: { ref, status } })
    if (r === undefined) return
    pushUndo(t('common.moved', { status: statusLabel(status) }), () => act('plugins.host_call', { id: plugin, method: 'app.undo', args: { ref } }))
  }
  return (
    <div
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
      <div className="px-6 py-4">
        <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>
          {frame.error}
        </ErrorLine>
      </div>
    )
  if (!frame.data) return <SkeletonList className="px-6 py-4" rows={6} />
  if (fixtureMode && !frame.data.builtin) return <EmptyState icon={<Puzzle />} title={view.label} description={t('plugins.frame_fixture')} />
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-plugin-view={view.key}>
      <PluginFrame key={frame.data.id} info={frame.data} active={active} route={route} context={context} />
    </div>
  )
}
