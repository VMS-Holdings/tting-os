// Tasks: 상태 탭 · 주제 필터 · 검색과 보기 자리 `tasks.view`. 내장 목록 · 보드도 플러그인 보기 칸으로 그린다 (04 §5-2).
// 맨 위 「보드」 보기는 같은 화면을 보드 보기로 고정해 쓴다.
import {
  Button,
  EmptyState,
  ErrorLine,
  FilterChip,
  Input,
  PageHeader,
  Segmented,
  SkeletonList,
  Tabs,
  TabsList,
  TabsTrigger,
  Toolbar,
  cn,
} from '@tting-os/ui'
import { Folder, KanbanSquare, ListChecks, Puzzle, Search } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { TASK_STATUSES, type PluginView, type TaskStatus } from '../../api-types'
import { useT } from '../../i18n'
import { usePluginDrag } from '../../parts/plugin-drag'
import { PluginFrame } from '../../parts/plugin-frame'
import { ViewChooser } from '../../parts/view-chooser'
import { statusLabel } from '../../parts/task'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { pushUndo } from '../../shell/undo'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from '../plugins/model'
import { matchTasks, REQUESTS, tabOf, topicOf, visibleTasks, type TaskTab } from './filter'

const SLOT = 'tasks.view'
const VIEW_KEY = 'tting-os.tasks.view'
const LIST = 'window.list'
const BOARD = 'window.board'

function storedView(): string {
  try {
    const v = localStorage.getItem(VIEW_KEY)
    return v === 'board' ? BOARD : v && v !== 'list' ? v : LIST
  } catch {
    return LIST
  }
}

function viewIcon(v: PluginView) {
  if (v.key === LIST || v.icon === 'list') return <ListChecks data-testid="view-list" />
  if (v.key === BOARD || v.icon === 'board') return <KanbanSquare data-testid="view-board" />
  return v.icon === 'folder' ? <Folder data-testid={`view-${v.key}`} /> : <Puzzle data-testid={`view-${v.key}`} />
}

export default function TasksScreen(p: ScreenProps) {
  return <TasksView {...p} />
}

export function TasksView({ route, active, board = false }: ScreenProps & { board?: boolean }) {
  const t = useT()
  const requests = !board && route.tab === REQUESTS
  const tasks = useLatest('app.tasks', requests ? { requests } : {}, { active, scopes: ['tasks'] })
  const views = useLatest('plugins.views', { slot: SLOT }, { active, scopes: ['plugins'] })
  const tabs = React.useMemo(() => slotTabs(views.data), [views.data])
  const [picked, setView] = React.useState<string>(storedView)
  const workspace = useWorkspace()
  const [tab, setTab] = React.useState<TaskTab>('all')
  const [topic, setTopic] = React.useState<string | null>(null)
  const [q, setQ] = React.useState('')

  React.useEffect(() => {
    if (board) return
    try {
      localStorage.setItem(VIEW_KEY, picked)
    } catch {
      /* 못 저장해도 이번 실행에는 쓴다 */
    }
  }, [picked, board])
  const options = tabs.length ? tabs.map((x) => x.tab) : FALLBACK_TABS(t)
  // 요청 거르기는 내장 보기만 안다
  const want = board ? BOARD : requests && !picked.startsWith('window.') ? LIST : picked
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
  const filtered = !!topic || !!needle || requests
  const context = React.useMemo(() => ({ workspace, q: needle, status: tab, topic, requests }), [workspace, needle, tab, topic, requests])
  const showAll = () => go({ screen: 'tasks' })
  React.useEffect(() => {
    if (requests) (setTab('all'), setTopic(null), setQ(''))
  }, [requests])
  const pickView = (key: string) => {
    setView(key)
    if (requests && !key.startsWith('window.')) showAll()
  }
  const swappable = tabs.filter((x) => x.candidates.length > 0)

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={board ? t('tasks.board') : t('tasks.title')}
        description={t('tasks.description', { n: all.length })}
        actions={
          board ? undefined : (
            <>
              <span data-tour="tasks-views" className="inline-flex">
                <Segmented<string> aria-label={t('tasks.view')} value={view.key} onChange={pickView} options={options.map((v) => ({ value: v.key, label: v.label, icon: viewIcon(v) }))} />
              </span>
              {swappable.length ? <ViewChooser slot={SLOT} rows={swappable} onDone={views.reload} /> : null}
            </>
          )
        }
        tabs={
          <Tabs value={tab} onValueChange={(v) => setTab(tabOf(v))}>
            <TabsList className="border-b-0">
              <TabsTrigger value="all" count={base.length}>
                {t('tasks.all')}
              </TabsTrigger>
              {TASK_STATUSES.map((s) => (
                <StatusTab key={s} status={s} count={countOf(s)} />
              ))}
            </TabsList>
          </Tabs>
        }
      />
      <Toolbar className="gap-2 border-b border-line">
        <div className="w-field">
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
        <span className="ml-2 text-meta text-ink2">{t('tasks.topics')}</span>
        <FilterChip active={!topic} onClick={() => setTopic(null)}>
          {t('tasks.all')}
        </FilterChip>
        {topics.slice(0, 8).map(([tp, n]) => (
          <FilterChip key={tp} active={topic === tp} count={n} onClick={() => setTopic(topic === tp ? null : tp)}>
            {tp}
          </FilterChip>
        ))}
        {filtered ? (
          <Button size="sm" variant="ghost" className="ml-auto" onClick={() => (setTopic(null), setQ(''), requests && showAll())}>
            {t('tasks.clear_filters')}
          </Button>
        ) : null}
      </Toolbar>
      {tasks.error ? (
        <div className="px-6 pt-3">
          <ErrorLine onRetry={tasks.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tasks.error}
          </ErrorLine>
        </div>
      ) : null}
      {board ? (
        <div data-tour="board-view" className="flex min-h-0 flex-1 flex-col">
          <PluginViewFrame view={view} active={active} context={context} />
        </div>
      ) : (
        <PluginViewFrame view={view} active={active} context={context} />
      )}
    </div>
  )
}

/** 상태 탭. 플러그인 칸에서 끌어 나온 할 일을 놓으면 그 플러그인 권한으로 옮긴다 */
function StatusTab({ status, count }: { status: TaskStatus; count: number }) {
  const t = useT()
  const drag = usePluginDrag()
  const [over, setOver] = React.useState(false)
  const target = drag?.ref ? drag : null
  const drop = async () => {
    setOver(false)
    if (!target?.ref) return
    const r = await act('plugins.host_call', { id: target.plugin, method: 'app.move', args: { ref: target.ref, status } })
    if (r === undefined) return
    const ref = target.ref
    pushUndo(t('common.moved', { status: statusLabel(status) }), () => act('plugins.host_call', { id: target.plugin, method: 'app.undo', args: { ref } }))
  }
  return (
    <TabsTrigger
      value={status}
      count={count}
      data-drop-status={target ? status : undefined}
      className={cn(target && 'rounded-sm outline-1 outline-dashed outline-line', over && 'bg-selected outline-ring')}
      onDragOver={(e) => {
        if (!target) return
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        if (!over) setOver(true)
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        if (!target) return
        e.preventDefault()
        void drop()
      }}
    >
      {statusLabel(status)}
    </TabsTrigger>
  )
}

const FALLBACK_TABS = (t: ReturnType<typeof useT>): PluginView[] => [
  { key: LIST, plugin: 'window', id: 'list', builtin: true, label: t('tasks.list'), icon: 'list', order: 10, replaces: null },
  { key: BOARD, plugin: 'window', id: 'board', builtin: true, label: t('tasks.board'), icon: 'board', order: 20, replaces: null },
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
