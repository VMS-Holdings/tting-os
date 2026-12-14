// Memo: 인박스(맥락 없음) vs With context · Enter 로 바로 추가 · 제자리 고치기/지우기
import {
  Card,
  EmptyState,
  ErrorLine,
  IconButton,
  InlineEdit,
  Input,
  ListRow,
  PageHeader,
  ScrollArea,
  Section,
  SkeletonList,
  toast,
} from '@tting-os/ui'
import { ArrowUpRight, Inbox, ListPlus, Pencil, StickyNote, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { Item } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { pushUndoRef } from '../../shell/undo'

export default function MemoScreen({ route, active }: ScreenProps) {
  const t = useT()
  const memos = useLatest('app.memos', {}, { active, scopes: ['memos'] })
  const tasks = useLatest('app.tasks', {}, { active, scopes: ['tasks'] })
  const [text, setText] = React.useState('')
  const [editing, setEditing] = React.useState<string | null>(null)

  const taskById = React.useMemo(() => {
    const m = new Map<string, Item>()
    for (const i of tasks.data?.items ?? []) m.set(i.id, i)
    return m
  }, [tasks.data])

  // 검색에서 들어온 메모로 스크롤
  React.useEffect(() => {
    if (!route.ref || !memos.data) return
    const el = document.querySelector(`[data-memo="${CSS.escape(route.ref)}"]`)
    el?.scrollIntoView({ block: 'center' })
  }, [route.ref, memos.data])

  const add = async () => {
    const title = text.trim()
    if (!title) return
    setText('')
    const item = await act('app.capture', { kind: 'note', title })
    if (item) {
      memos.set((p) => (p ? { ...p, inbox: [item, ...p.inbox] } : p))
      toast(t('memo.added'), { level: 'ok' })
    } else setText(title)
  }

  const save = async (m: Item, title: string) => {
    setEditing(null)
    memos.set((p) => p && { inbox: p.inbox.map((x) => (x.ref === m.ref ? { ...x, title } : x)), with_context: p.with_context.map((x) => (x.ref === m.ref ? { ...x, title } : x)) })
    if (await act('app.update', { ref: m.ref, title })) pushUndoRef(t('common.saved'), m.ref, memos.reload)
    else memos.reload()
  }

  const remove = async (m: Item) => {
    memos.set((p) => p && { inbox: p.inbox.filter((x) => x.ref !== m.ref), with_context: p.with_context.filter((x) => x.ref !== m.ref) })
    if ((await act('app.delete', { ref: m.ref })) !== undefined) pushUndoRef(t('common.deleted'), m.ref, memos.reload)
    else memos.reload()
  }

  const toTask = async (m: Item) => {
    const task = await act('app.capture', { kind: 'task', title: m.title ?? '', body: m.body ?? undefined })
    if (!task) return
    await act('app.delete', { ref: m.ref })
    memos.reload()
    toast(t('memo.made_task'), { level: 'ok', onClick: () => go(taskRoute(task.ref)) })
  }

  const row = (m: Item, ctx: boolean) => {
    const linked = ctx && typeof m.meta.task_id === 'string' ? taskById.get(m.meta.task_id) : undefined
    const linkRef = ctx && typeof m.meta.task_id === 'string' ? `#${m.meta.task_id}` : null
    // 고치는 중이면 같은 높이의 입력 줄
    if (editing === m.ref)
      return (
        <div key={m.ref} data-memo={m.ref} className="flex min-h-10 items-center gap-3 rounded-md bg-selected px-3 py-1.5">
          <StickyNote className="size-4 shrink-0 text-ink2" />
          <InlineEdit value={m.title ?? ''} editing label={t('memo.edit_label')} onSave={(v) => void save(m, v)} onCancel={() => setEditing(null)} />
        </div>
      )
    return (
      <ListRow
        key={m.ref}
        data-memo={m.ref}
        selected={route.ref === m.ref}
        leading={<StickyNote className="size-4 text-ink2" />}
        title={m.title ?? ''}
        subtitle={
          linkRef ? (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                go(taskRoute(linkRef))
              }}
              className="inline-flex max-w-full cursor-default items-center gap-1 text-ink2 hover:text-ink"
            >
              <ArrowUpRight className="size-3 shrink-0" />
              <span className="truncate">{linked?.title ?? linkRef}</span>
            </button>
          ) : undefined
        }
        actions={
          // 평소엔 시각, 올리면 버튼 (같은 자리)
          <span className="flex w-row-actions items-center justify-end">
            <span className="text-meta text-ink2 group-hover:hidden group-focus-within:hidden">{ago(m.created_at)}</span>
            <span className="hidden items-center gap-0.5 group-hover:flex group-focus-within:flex">
              {!ctx ? (
                <IconButton size="sm" label={t('memo.to_task')} onClick={() => void toTask(m)}>
                  <ListPlus />
                </IconButton>
              ) : null}
              <IconButton size="sm" label={t('common.edit')} onClick={() => setEditing(m.ref)}>
                <Pencil />
              </IconButton>
              <IconButton size="sm" label={t('common.delete')} onClick={() => void remove(m)}>
                <Trash2 />
              </IconButton>
            </span>
          </span>
        }
        onDoubleClick={() => setEditing(m.ref)}
      />
    )
  }

  const d = memos.data
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('memo.title')}
        description={t('memo.description', { inbox: d?.inbox.length ?? 0, ctx: d?.with_context.length ?? 0 })}
      />
      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto flex max-w-page flex-col gap-5 px-6 py-5">
          <Input
            data-testid="memo-input"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                e.preventDefault()
                void add()
              } else if (e.key === 'Escape') setText('')
            }}
            icon={<Pencil />}
            placeholder={t('memo.placeholder')}
            aria-label={t('memo.placeholder')}
          />
          {memos.error ? (
            <ErrorLine onRetry={memos.reload} retryLabel={t('common.retry')}>
              {t('common.load_failed')}: {memos.error}
            </ErrorLine>
          ) : !d ? (
            <SkeletonList rows={6} />
          ) : (
            <>
              <Section
                title={t('memo.inbox')}
                count={d.inbox.length}
                actions={<span className="text-meta text-ink2">{t('memo.inbox_hint')}</span>}
              >
                <Card className="p-1">
                  {d.inbox.length ? (
                    d.inbox.map((m) => row(m, false))
                  ) : (
                    <EmptyState compact icon={<Inbox />} title={t('memo.inbox_empty')} description={t('memo.inbox_empty_desc')} />
                  )}
                </Card>
              </Section>
              <Section
                title={t('memo.with_context')}
                count={d.with_context.length}
                actions={<span className="text-meta text-ink2">{t('memo.with_context_hint')}</span>}
              >
                <Card className="p-1">
                  {d.with_context.length ? (
                    d.with_context.map((m) => row(m, true))
                  ) : (
                    <EmptyState compact title={t('memo.ctx_empty')} />
                  )}
                </Card>
              </Section>
            </>
          )}
        </div>
      </ScrollArea>
    </div>
  )
}
