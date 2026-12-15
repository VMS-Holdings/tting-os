// 내장 window 의 할 일 보기(목록 · 보드). 외부 플러그인처럼 칸 안만 그리고 앱 자료는 host 로만 받는다.
import { Button, Card, Checkbox, EmptyState, ErrorLine, KanbanColumn, ListRow, ScrollArea, Section, SkeletonList, cn } from '@tting-os/ui'
import { GitMerge, ListChecks } from 'lucide-react'
import * as React from 'react'
import { TASK_STATUSES, type Item, type TaskStatus } from '../../api-types'
import { ago, t, useT } from '../../i18n'
import { type MergeCard, MergeBar, useMerge } from '../../parts/merge'
import { StatusIcon, statusLabel, StatusName, TaskCard, TaskMenu, TaskMeta, type TaskOps } from '../../parts/task'
import { inTab, matchTasks, tabOf, visibleTasks } from '../../screens/tasks/filter'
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
  remove: async (i) => {
    try {
      await bridge.host('app.delete', { ref: i.ref })
      bridge.undoable(t('common.deleted'), i.ref)
    } catch (e) {
      if (!(e instanceof bridge.HostError && e.code === 'canceled')) fail(e)
    }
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
  const merge = useMerge()
  const workspace = context?.workspace ?? null

  const load = React.useCallback(() => {
    bridge
      .host<{ items: Item[] }>('app.tasks', workspace ? { workspace } : {})
      .then((r) => (setItems(r.items), setError(null)))
      .catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)))
  }, [workspace])
  React.useEffect(load, [load, tick])

  const all = React.useMemo(() => visibleTasks(items ?? []), [items])
  const tab = tabOf(context?.status)
  const shown = inTab(matchTasks(all, context?.q ?? '', context?.topic ?? null), tab)

  const onDrop = (col: TaskStatus) => (ref: string) => {
    const it = all.find((i) => i.ref === ref)
    if (!it || it.status === col) return
    setItems((p) => p && p.map((x) => (x.ref === ref ? { ...x, status: col } : x)))
    void ops.move(it, col).then(load)
  }

  if (error)
    return (
      <div className="px-6 py-4">
        <ErrorLine onRetry={load} retryLabel={tr('common.retry')}>
          {tr('common.load_failed')}: {error}
        </ErrorLine>
      </div>
    )
  if (!items) return <SkeletonList className="px-6 py-4" rows={8} />

  const bar = (
    <div className="flex items-center gap-2 px-6 pt-3">
      <div className="min-w-0 flex-1">
        <MergeBar m={merge} items={all} onDone={load} merge={mergeVia} />
      </div>
      {merge.on ? null : (
        <Button size="sm" variant="ghost" onClick={merge.start}>
          <GitMerge />
          {tr('tasks.merge_mode')}
        </Button>
      )}
    </div>
  )

  if (view === BOARD)
    return (
      <div className="flex h-full min-h-0 flex-col">
        {bar}
        <div className={cn('grid min-h-0 flex-1 gap-2 px-6 py-4', tab === 'all' ? 'grid-cols-6' : 'max-w-page-read grid-cols-1')}>
          {TASK_STATUSES.filter((c) => tab === 'all' || c === tab).map((col) => {
            const list = shown.filter((i) => i.status === col)
            return (
              <KanbanColumn
                key={col}
                title={<StatusName status={col} />}
                count={list.length}
                onDropRef={merge.on ? undefined : onDrop(col)}
                empty={tr('tasks.column_empty')}
                className={tab === 'all' ? undefined : 'col-span-2'}
              >
                {list.map((it) => (
                  <TaskCard
                    key={it.ref}
                    item={it}
                    merge={merge.cardProps(it)}
                    ops={ops}
                    onDragStart={() => bridge.dragStart(it.title ?? it.ref, it.ref)}
                    onDragEnd={bridge.dragEnd}
                  />
                ))}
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
      <div className="mx-auto flex max-w-page-wide flex-col gap-4 px-6 py-5">
        {(tab === 'all' ? TASK_STATUSES : [tab]).map((col) => {
          const list = shown.filter((i) => i.status === col)
          if (!list.length) return null
          return (
            <Section key={col} title={<StatusName status={col} />} count={list.length}>
              <Card className="p-1">
                {list.map((it) => (
                  <TaskRow key={it.ref} item={it} merge={merge.cardProps(it)} />
                ))}
              </Card>
            </Section>
          )
        })}
      </div>
    </ScrollArea>
  )
}

/** 목록 한 줄: 제목 · 메타 · ref · 갱신 · ⋯. 칸 밖(상태 탭)으로 끌 수 있다 */
function TaskRow({ item, merge }: { item: Item; merge?: MergeCard }) {
  const tr = useT()
  return (
    <div
      draggable={!merge}
      onDragStart={(e) => {
        e.dataTransfer.setData('application/x-tting-os-ref', item.ref)
        e.dataTransfer.effectAllowed = 'move'
        bridge.dragStart(item.title ?? item.ref, item.ref)
      }}
      onDragEnd={bridge.dragEnd}
    >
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
        title={item.title ?? tr('tasks.untitled')}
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
        actions={merge ? undefined : <TaskMenu item={item} ops={ops} />}
        onClick={() => (merge ? merge.onToggle() : ops.open(item))}
      />
    </div>
  )
}
