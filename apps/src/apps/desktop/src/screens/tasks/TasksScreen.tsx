// Tasks: 상태 탭 · 주제 필터 · 검색과 보기 자리 `tasks.view`. 내장 목록 · 보드도 플러그인 보기 칸으로 그린다 (04 §5-2)
import {
  Button,
  EmptyState,
  ErrorLine,
  FilterChip,
  Input,
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PageHeader,
  Segmented,
  SkeletonList,
  Tabs,
  TabsList,
  TabsTrigger,
  Toolbar,
  cn,
} from '@tting-os/ui'
import { ChevronDown, Folder, KanbanSquare, ListChecks, Puzzle, Search } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { TASK_STATUSES, type PluginView, type TaskStatus } from '../../api-types'
import { useT } from '../../i18n'
import { usePluginDrag } from '../../parts/plugin-drag'
import { PluginFrame } from '../../parts/plugin-frame'
import { statusLabel } from '../../parts/task'
import { act, useLatest } from '../../shell/data'
import type { ScreenProps } from '../../shell/nav'
import { pushUndo } from '../../shell/undo'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from '../plugins/model'
import { matchTasks, tabOf, topicOf, visibleTasks, type TaskTab } from './filter'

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

export default function TasksScreen({ active }: ScreenProps) {
  const t = useT()
  const tasks = useLatest('app.tasks', {}, { active, scopes: ['tasks'] })
  const views = useLatest('plugins.views', { slot: SLOT }, { active, scopes: ['plugins'] })
  const tabs = React.useMemo(() => slotTabs(views.data), [views.data])
  const [picked, setView] = React.useState<string>(storedView)
  const workspace = useWorkspace()
  const [tab, setTab] = React.useState<TaskTab>('all')
  const [topic, setTopic] = React.useState<string | null>(null)
  const [q, setQ] = React.useState('')

  React.useEffect(() => {
    try {
      localStorage.setItem(VIEW_KEY, picked)
    } catch {
      /* 못 저장해도 이번 실행에는 쓴다 */
    }
  }, [picked])
  const options = tabs.length ? tabs.map((x) => x.tab) : FALLBACK_TABS(t)
  const view = options.find((v) => v.key === picked) ?? tabs.find((x) => x.base.key === picked)?.tab ?? options[0]!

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
  const filtered = !!topic || !!needle
  const context = React.useMemo(() => ({ workspace, q: needle, status: tab, topic }), [workspace, needle, tab, topic])
  const swappable = tabs.filter((x) => x.candidates.length > 0)

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('tasks.title')}
        description={t('tasks.description', { n: all.length })}
        actions={
          <>
            <span data-tour="tasks-views" className="inline-flex">
              <Segmented<string> aria-label={t('tasks.view')} value={view.key} onChange={setView} options={options.map((v) => ({ value: v.key, label: v.label, icon: viewIcon(v) }))} />
            </span>
            {swappable.length ? <ViewChooser rows={swappable} onDone={views.reload} /> : null}
          </>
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
          <Button size="sm" variant="ghost" className="ml-auto" onClick={() => (setTopic(null), setQ(''))}>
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
      <PluginViewFrame view={view} active={active} context={context} />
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

/** 같은 자리를 노리는 보기가 있으면 고르는 메뉴. 고르기 전에는 원래 보기가 남는다 */
function ViewChooser({ rows, onDone }: { rows: ReturnType<typeof slotTabs>; onDone: () => void }) {
  const t = useT()
  const choose = async (base: string, use: string) => {
    if ((await act('plugins.choose_view', { slot: SLOT, view: base, use: use === base ? null : use })) !== undefined) onDone()
  }
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={t('plugins.view.choose')} data-testid="view-chooser">
          <ChevronDown />
        </Button>
      </MenuTrigger>
      <MenuContent>
        {rows.map((r) => (
          <React.Fragment key={r.base.key}>
            <MenuLabel>{t('plugins.view.choose_for', { name: r.base.label })}</MenuLabel>
            <MenuRadioGroup value={r.tab.key} onValueChange={(v) => void choose(r.base.key, v)}>
              {[r.base, ...r.candidates].map((c) => (
                <MenuRadioItem key={c.key} value={c.key}>
                  {c.builtin ? t('plugins.view.original', { name: c.label }) : t('plugins.view.from', { name: c.label, plugin: c.plugin })}
                </MenuRadioItem>
              ))}
            </MenuRadioGroup>
          </React.Fragment>
        ))}
      </MenuContent>
    </Menu>
  )
}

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
