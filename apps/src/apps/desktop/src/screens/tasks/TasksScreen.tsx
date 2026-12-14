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
import { GitMerge, KanbanSquare, ListChecks, Search } from 'lucide-react'
import * as React from 'react'
import { TASK_STATUSES, type Item, type TaskStatus } from '../../api-types'
import { ago, useT } from '../../i18n'
import { type MergeCard, MergeBar, useMerge } from '../../parts/merge'
import { moveTask, StatusIcon, statusLabel, StatusName, TaskCard, TaskMenu, TaskMeta } from '../../parts/task'
import { useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'

type View = 'list' | 'board'
type Tab = 'all' | TaskStatus

const topicOf = (i: Item) => (typeof i.meta.topic === 'string' && i.meta.topic ? i.meta.topic : null)

export default function TasksScreen({ active }: ScreenProps) {
  const t = useT()
  const tasks = useLatest('app.tasks', {}, { active, scopes: ['tasks'] })
  const [view, setView] = React.useState<View>(() => (localStorage.getItem('tting-os.tasks.view') === 'board' ? 'board' : 'list'))
  const [tab, setTab] = React.useState<Tab>('all')
  const [topic, setTopic] = React.useState<string | null>(null)
  const [q, setQ] = React.useState('')
  const merge = useMerge()

  React.useEffect(() => localStorage.setItem('tting-os.tasks.view', view), [view])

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

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('tasks.title')}
        description={t('tasks.description', { n: all.length })}
        actions={
          <>
            <Button size="sm" variant={merge.on ? 'accent' : 'secondary'} onClick={merge.on ? merge.stop : merge.start}>
              <GitMerge />
              {t('tasks.merge_mode')}
            </Button>
            <Segmented<View>
              aria-label={t('tasks.view')}
              value={view}
              onChange={setView}
              options={[
                { value: 'list', label: t('tasks.list'), icon: <ListChecks data-testid="view-list" /> },
                { value: 'board', label: t('tasks.board'), icon: <KanbanSquare data-testid="view-board" /> },
              ]}
            />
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

      {merge.on ? (
        <div className="px-6 pt-3">
          <MergeBar m={merge} items={all} onDone={tasks.reload} />
        </div>
      ) : null}

      {tasks.error ? (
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
