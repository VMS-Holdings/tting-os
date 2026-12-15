// Tasks: 전체 할 일 목록/보드 · 상태 탭 · 주제 필터 · 검색 · 합치기 모드
import {
  Button,
  Card,
  Checkbox,
  EmptyState,
  ErrorLine,
  FilterChip,
  Input,
  KanbanColumn,
  ListRow,
  Menu,
  MenuContent,
  MenuLabel,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PageHeader,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  Tabs,
  TabsList,
  TabsTrigger,
  Toolbar,
  cn,
} from '@tting-os/ui'
import { ChevronDown, Folder, GitMerge, KanbanSquare, ListChecks, Puzzle, Search } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { TASK_STATUSES, type Item, type PluginView, type TaskStatus } from '../../api-types'
import { ago, useT } from '../../i18n'
import { type MergeCard, MergeBar, useMerge } from '../../parts/merge'
import { moveTask, StatusIcon, statusLabel, StatusName, TaskCard, TaskMenu, TaskMeta } from '../../parts/task'
import { PluginFrame } from '../../parts/plugin-frame'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from '../plugins/model'

type Tab = 'all' | TaskStatus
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

const topicOf = (i: Item) => (typeof i.meta.topic === 'string' && i.meta.topic ? i.meta.topic : null)

export default function TasksScreen({ active }: ScreenProps) {
  const t = useT()
  const tasks = useLatest('app.tasks', {}, { active, scopes: ['tasks'] })
  const views = useLatest('plugins.views', { slot: SLOT }, { active, scopes: ['plugins'] })
  const tabs = React.useMemo(() => slotTabs(views.data), [views.data])
  const [picked, setView] = React.useState<string>(storedView)
  const workspace = useWorkspace()
  const [tab, setTab] = React.useState<Tab>('all')
  const [topic, setTopic] = React.useState<string | null>(null)
  const [q, setQ] = React.useState('')
  const merge = useMerge()

  React.useEffect(() => {
    try {
      localStorage.setItem(VIEW_KEY, picked)
    } catch {
      /* 못 저장해도 이번 실행에는 쓴다 */
    }
  }, [picked])
  const current = tabs.find((x) => x.tab.key === picked || x.base.key === picked)?.tab
  const view = current?.key ?? (picked === BOARD ? BOARD : LIST)
  const pluginView = current && !current.builtin ? current : null

  const all = React.useMemo(() => (tasks.data?.items ?? []).filter((i) => i.status !== 'canceled'), [tasks.data])
  const topics = React.useMemo(() => {
    const m = new Map<string, number>()
    for (const i of all) {
      const tp = topicOf(i)
      if (tp) m.set(tp, (m.get(tp) ?? 0) + 1)
    }
    return [...m.entries()].sort((a, b) => b[1] - a[1])
  }, [all])

  // 탭 · 주제 · 검색어 거르기 (탭 수는 탭을 빼고 센다)
  const needle = q.trim().toLowerCase()
  const base = all.filter(
    (i) =>
      (!topic || topicOf(i) === topic) &&
      (!needle || (i.title ?? '').toLowerCase().includes(needle) || (i.body ?? '').toLowerCase().includes(needle) || i.ref.toLowerCase().includes(needle)),
  )
  const shown = tab === 'all' ? base : base.filter((i) => i.status === tab)
  const countOf = (s: TaskStatus) => base.filter((i) => i.status === s).length

  const onDrop = (col: TaskStatus) => (ref: string) => {
    const it = all.find((i) => i.ref === ref)
    if (!it || it.status === col) return
    tasks.set((p) => (p ? { items: p.items.map((x) => (x.ref === ref ? { ...x, status: col } : x)) } : p))
    void moveTask(it, col).then(tasks.reload)
  }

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
            {pluginView ? null : (
              <Button size="sm" variant={merge.on ? 'accent' : 'secondary'} onClick={merge.on ? merge.stop : merge.start}>
                <GitMerge />
                {t('tasks.merge_mode')}
              </Button>
            )}
            <span data-tour="tasks-views" className="inline-flex">
              <Segmented<string>
                aria-label={t('tasks.view')}
                value={view}
                onChange={setView}
                options={(tabs.length ? tabs.map((x) => x.tab) : FALLBACK_TABS(t)).map((v) => ({ value: v.key, label: v.label, icon: viewIcon(v) }))}
              />
            </span>
            {swappable.length ? <ViewChooser rows={swappable} onDone={views.reload} /> : null}
          </>
        }
        tabs={
          <Tabs value={tab} onValueChange={(v) => setTab(v === 'all' ? 'all' : (TASK_STATUSES.find((c) => c === v) ?? 'all'))}>
            <TabsList className="border-b-0">
              <TabsTrigger value="all" count={base.length}>
                {t('tasks.all')}
              </TabsTrigger>
              {TASK_STATUSES.map((s) => (
                <TabsTrigger key={s} value={s} count={countOf(s)}>
                  {statusLabel(s)}
                </TabsTrigger>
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
      </Toolbar>

      {pluginView ? (
        <PluginViewFrame view={pluginView} active={active} context={context} />
      ) : merge.on ? (
        <div className="px-6 pt-3">
          <MergeBar m={merge} items={all} onDone={tasks.reload} />
        </div>
      ) : null}

      {pluginView ? null : tasks.error ? (
        <div className="px-6 py-4">
          <ErrorLine onRetry={tasks.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tasks.error}
          </ErrorLine>
        </div>
      ) : !tasks.data ? (
        <div className="px-6 py-4">
          <SkeletonList rows={8} />
        </div>
      ) : view === 'board' ? (
        <div className={cn('grid min-h-0 flex-1 gap-2 px-6 py-4', tab === 'all' ? 'grid-cols-6' : 'max-w-page-read grid-cols-1')}>
          {TASK_STATUSES.filter((c) => tab === 'all' || c === tab).map((col) => {
            const items = shown.filter((i) => i.status === col)
            return (
              <KanbanColumn
                key={col}
                title={<StatusName status={col} />}
                count={items.length}
                onDropRef={merge.on ? undefined : onDrop(col)}
                empty={t('tasks.column_empty')}
                className={tab === 'all' ? undefined : 'col-span-2'}
              >
                {items.map((it) => (
                  <TaskCard key={it.ref} item={it} merge={merge.cardProps(it)} />
                ))}
              </KanbanColumn>
            )
          })}
        </div>
      ) : shown.length === 0 ? (
        <EmptyState
          icon={<ListChecks />}
          title={t('tasks.empty')}
          description={t('tasks.empty_desc')}
          action={
            filtered ? (
              <Button size="sm" onClick={() => (setTopic(null), setQ(''))}>
                {t('tasks.clear_filters')}
              </Button>
            ) : undefined
          }
        />
      ) : (
        <ScrollArea className="min-h-0 flex-1">
          <div className="mx-auto flex max-w-page-wide flex-col gap-4 px-6 py-5">
            {(tab === 'all' ? TASK_STATUSES : [tab]).map((col) => {
              const items = shown.filter((i) => i.status === col)
              if (!items.length) return null
              return (
                <Section key={col} title={<StatusName status={col} />} count={items.length}>
                  <Card className="p-1">
                    {items.map((it) => (
                      <TaskRow key={it.ref} item={it} merge={merge.cardProps(it)} />
                    ))}
                  </Card>
                </Section>
              )
            })}
          </div>
        </ScrollArea>
      )}
    </div>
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
  if (fixtureMode) return <EmptyState icon={<Puzzle />} title={view.label} description={t('plugins.frame_fixture')} />
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-plugin-view={view.key}>
      <PluginFrame info={frame.data} active={active} route={route} context={context} />
    </div>
  )
}

/** 목록 한 줄: 제목 · 메타 · ref · 갱신 · ⋯ */
function TaskRow({ item, merge }: { item: Item; merge?: MergeCard }) {
  const t = useT()
  return (
    <ListRow
      leading={
        merge ? (
          <span onClick={(e) => e.stopPropagation()}>
            <Checkbox checked={merge.checked} onCheckedChange={merge.onToggle} aria-label={item.title ?? item.ref} />
          </span>
        ) : (
          <StatusIcon status={item.status} />
        )
      }
      selected={merge?.keep}
      title={item.title ?? t('tasks.untitled')}
      subtitle={
        <span className="inline-flex min-w-0 items-center gap-2">
          <TaskMeta item={item} />
        </span>
      }
      meta={
        <>
          <span className="font-mono text-min">{item.ref}</span>
          <span className="w-16 text-right">{ago(item.updated_at)}</span>
        </>
      }
      actions={merge ? undefined : <TaskMenu item={item} />}
      onClick={() => (merge ? merge.onToggle() : go(taskRoute(item.ref)))}
    />
  )
}
