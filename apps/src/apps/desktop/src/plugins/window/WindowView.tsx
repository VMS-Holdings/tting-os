// 내장 window 의 할 일 보기(목록 · 보드). 외부 플러그인처럼 칸 안만 그리고 앱 자료는 host 로만 받는다.
import { Button, Card, EmptyState, ErrorLine, Input, KanbanColumn, ScrollArea, Section, SkeletonList, cn } from '@tting-task-manager/ui'
import { ListChecks, Plus } from 'lucide-react'
import * as React from 'react'
import { BOARD_COLUMNS, TASK_STATUSES, type Item, type LiveTask, type TaskStatus } from '../../api-types'
import { ago, t, useT } from '../../i18n'
import { type LiveKinds, liveKinds } from '../../parts/live'
import { MergeBar, useMerge } from '../../parts/merge'
import { statusLabel, StatusName, TaskCard, type TaskOps, TaskRef, TaskRow } from '../../parts/task'
import { dueFilterOf, inTab, matchTasks, tabOf, visibleTasks } from '../../screens/tasks/filter'
import { shellAction, useCommand } from '../../shell/actions'
import * as bridge from './bridge'

export const BOARD = 'board'

const fail = (e: unknown) => bridge.toast(t('common.error', { message: e instanceof Error ? e.message : String(e) }), 'error')

/** 성공 값, 실패면 셸 토스트 뒤 undefined */
async function hostAct<T>(method: string, args: Record<string, unknown>): Promise<T | undefined> {
  try {
    return await bridge.host<T>(method, args)
  } catch (e) {
    fail(e)
    return undefined
  }
}

const ops: TaskOps = {
  open: (i) => bridge.openTask(i.ref),
  move: async (i, status) => {
    if (i.status === status) return
    if ((await hostAct('app.move', { ref: i.ref, status })) !== undefined) bridge.undoable(t('common.moved', { status: statusLabel(status) }), i.ref)
  },
  decide: async (i, action) => {
    const label = action === 'tomorrow' ? 'tasks.decided_tomorrow' : action === 'ignore' ? 'tasks.decided_ignore' : 'tasks.decided_today'
    if ((await hostAct('app.decide', { ref: i.ref, action })) !== undefined) bridge.undoable(t(label), i.ref)
  },
  update: async (i, patch) => {
    if ((await hostAct('app.update', { ref: i.ref, ...patch })) !== undefined) bridge.undoable(t('common.saved'), i.ref)
  },
}

const mergeVia = async (keep: string, merge: string[]) => {
  const r = await hostAct<{ merged: string[] }>('app.merge', { keep, merge })
  if (r) bridge.toast(t('tasks.merged', { n: r.merged.length }), 'ok')
  return r
}

export function WindowView({ view, context, tick }: { view: string | null; context: bridge.FrameContext | null; tick: number }) {
  const tr = useT()
  const [items, setItems] = React.useState<Item[] | null>(null)
  const [error, setError] = React.useState<string | null>(null)
  const [live, setLive] = React.useState<LiveKinds>(new Map())
  const merge = useMerge()
  useCommand('merge', merge.start)
  const workspace = context?.workspace ?? null
  const requests = !!context?.requests
  const seq = React.useRef(0)

  const load = React.useCallback(() => {
    const my = ++seq.current
    bridge
      .host<{ items: Item[] }>('app.tasks', { ...(workspace ? { workspace } : {}), ...(requests ? { requests } : {}) })
      .then((r) => my === seq.current && (setItems(r.items), setError(null)))
      .catch((e: unknown) => my === seq.current && setError(e instanceof Error ? e.message : String(e)))
    // 카드 표시(승인 대기 · 결과 확인 · 작업 중)는 없어도 목록은 보인다
    bridge
      .host<{ items: LiveTask[] }>('runs.live', workspace ? { workspace } : {})
      .then((r) => my === seq.current && setLive(liveKinds(r.items)))
      .catch(() => {})
  }, [workspace, requests])
  React.useEffect(load, [load, tick])

  const all = React.useMemo(() => visibleTasks(items ?? []), [items])
  const tab = tabOf(context?.status)
  const shown = inTab(matchTasks(all, { q: context?.q, topic: context?.topic, assignee: context?.assignee, me: context?.me, due: dueFilterOf(context?.due), project: context?.project }), tab)

  const onDrop = (col: TaskStatus) => (ref: string) => {
    const it = all.find((i) => i.ref === ref)
    if (!it || it.status === col) return
    setItems((p) => p && p.map((x) => (x.ref === ref ? { ...x, status: col } : x)))
    void ops.move(it, col).then(load)
  }

  if (error)
    return (
      <div className="px-screen-x py-4">
        <ErrorLine onRetry={load} retryLabel={tr('common.retry')}>
          {tr('common.load_failed')}: {error}
        </ErrorLine>
      </div>
    )
  if (!items) return <SkeletonList className="px-screen-x py-4" rows={8} />

  const bar = merge.on ? (
    <div className="px-screen-x pt-3">
      <MergeBar m={merge} items={all} onDone={load} merge={mergeVia} />
    </div>
  ) : null
  const add = async (title: string, status: TaskStatus) => {
    if ((await hostAct('app.capture', { kind: 'task', title, status, ...(workspace ? { workspace } : {}) })) !== undefined) load()
  }

  // 할 일이 하나도 없으면 빈 칸 다섯 대신 무엇을 하면 되는지 보인다
  if (all.length === 0 && !requests)
    return (
      <div data-testid="tasks-none" className="h-full">
        <EmptyState
          className="h-full"
          icon={<ListChecks />}
          title={tr('tasks.none')}
          description={tr('tasks.none_desc')}
          action={
            <Button variant="primary" onClick={() => shellAction('new_task')}>
              <Plus />
              {tr('tasks.first_task')}
            </Button>
          }
        />
      </div>
    )

  if (view === BOARD)
    return (
      <div className="flex h-full min-h-0 flex-col">
        {bar}
        <div className={cn('grid min-h-0 flex-1 gap-2 px-screen-x py-4', tab === 'all' ? 'grid-cols-[repeat(5,minmax(var(--spacing-board-col),1fr))] overflow-x-auto' : 'max-w-page-read grid-cols-1')}>
          {(tab === 'all' ? BOARD_COLUMNS : [tab]).map((col) => {
            const list = shown.filter((i) => i.status === col)
            return (
              <KanbanColumn
                key={col}
                title={<StatusName status={col} />}
                count={list.length}
                onDropRef={merge.on ? undefined : onDrop(col)}
                empty={tr('tasks.column_empty')}
                underFloat
                className={tab === 'all' ? undefined : 'col-span-2'}
              >
                {list.map((it) => (
                  <TaskCard
                    key={it.ref}
                    item={it}
                    merge={merge.cardProps(it)}
                    ops={ops}
                    live={live.get(it.ref)}
                    onDragStart={() => bridge.dragStart(it.title ?? it.ref, it.ref)}
                  />
                ))}
                {merge.on || col === 'canceled' ? null : <AddTask onAdd={(title) => add(title, col)} />}
              </KanbanColumn>
            )
          })}
        </div>
      </div>
    )

  if (shown.length === 0)
    return (
      <div className="flex h-full flex-col">
        {bar}
        <EmptyState icon={<ListChecks />} title={tr('tasks.empty')} description={tr('tasks.empty_desc')} />
      </div>
    )

  return (
    <ScrollArea className="h-full">
      {bar}
      <div className="mx-auto flex max-w-page-wide flex-col gap-4 px-screen-x pt-5 pb-float-clear">
        {(tab === 'all' ? TASK_STATUSES : [tab]).map((col) => {
          const list = shown.filter((i) => i.status === col)
          if (!list.length) return null
          return (
            <Section key={col} title={<StatusName status={col} />} count={list.length}>
              <Card className="p-1">
                {list.map((it) => (
                  <TaskRow
                    key={it.ref}
                    item={it}
                    live={live.get(it.ref)}
                    trail={
                      <>
                        <TaskRef value={it.ref} />
                        <span className="w-16 text-right">{ago(it.updated_at)}</span>
                      </>
                    }
                    merge={merge.cardProps(it)}
                    ops={ops}
                    draggable={!merge.on}
                    onDragStart={(e) => {
                      e.dataTransfer.setData('application/x-tting-task-manager-ref', it.ref)
                      e.dataTransfer.effectAllowed = 'move'
                      bridge.dragStart(it.title ?? it.ref, it.ref)
                    }}
                  />
                ))}
              </Card>
            </Section>
          )
        })}
      </div>
    </ScrollArea>
  )
}

/** 보드 칸 아래 「+ 할 일」: 누르면 제목 입력칸, Enter 로 그 칸에 만든다 */
function AddTask({ onAdd }: { onAdd: (title: string) => Promise<void> }) {
  const tr = useT()
  const [open, setOpen] = React.useState(false)
  const [title, setTitle] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const submit = async () => {
    const q = title.trim()
    if (!q || busy) return
    setBusy(true)
    await onAdd(q)
    setBusy(false)
    setTitle('')
  }
  if (!open)
    return (
      <button
        type="button"
        data-testid="column-add"
        onClick={() => setOpen(true)}
        className="flex h-7 w-full cursor-default items-center gap-1.5 rounded-md px-2 text-meta text-ink2 hover:bg-hover hover:text-ink"
      >
        <Plus className="size-3.5" />
        {tr('tasks.add_here')}
      </button>
    )
  return (
    <Input
      size="sm"
      autoFocus
      value={title}
      disabled={busy}
      onChange={(e) => setTitle(e.target.value)}
      onBlur={() => !title.trim() && setOpen(false)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && !e.nativeEvent.isComposing) void submit()
        if (e.key === 'Escape') (setTitle(''), setOpen(false))
      }}
      placeholder={tr('tasks.add_placeholder')}
      aria-label={tr('tasks.add_placeholder')}
    />
  )
}
