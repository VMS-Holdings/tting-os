// 받은 메모: 할 일에 붙지 않은 빠른 메모. 페이지나 할 일로 옮긴다
import { Card, EmptyState, ErrorLine, IconButton, InlineEdit, Input, ListRow, ScrollArea, SkeletonList, toast } from '@tting-os/ui'
import { FilePlus, History, Inbox, ListPlus, Pencil, StickyNote, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { Item } from '../../api-types'
import { ago, useT } from '../../i18n'
import { ActivityList } from '../../parts/activity'
import { act, useLatest } from '../../shell/data'
import { go, taskRoute } from '../../shell/nav'
import { pushUndoRef } from '../../shell/undo'

export function InboxView({ highlight, active, onOpen }: { highlight: string | undefined; active: boolean; onOpen: (key: string) => void }) {
  const t = useT()
  const memos = useLatest('app.memos', {}, { active, scopes: ['memos'] })
  const [text, setText] = React.useState('')
  const [editing, setEditing] = React.useState<string | null>(null)
  const [logOf, setLogOf] = React.useState<string | null>(null)
  const inbox = memos.data?.inbox ?? []

  React.useEffect(() => {
    if (!highlight || !memos.data) return
    document.querySelector(`[data-memo="${CSS.escape(highlight)}"]`)?.scrollIntoView({ block: 'center' })
  }, [highlight, memos.data])

  const drop = (ref: string) => memos.set((p) => p && { ...p, inbox: p.inbox.filter((x) => x.ref !== ref) })

  const add = async () => {
    const title = text.trim()
    if (!title) return
    setText('')
    const item = await act('app.capture', { kind: 'note', title })
    if (item) {
      memos.set((p) => (p ? { ...p, inbox: [item, ...p.inbox] } : p))
      toast(t('note.memo_added'), { level: 'ok' })
    } else setText(title)
  }

  const save = async (m: Item, title: string) => {
    setEditing(null)
    memos.set((p) => p && { ...p, inbox: p.inbox.map((x) => (x.ref === m.ref ? { ...x, title } : x)) })
    if (await act('app.update', { ref: m.ref, title })) pushUndoRef(t('common.saved'), m.ref, memos.reload)
    else memos.reload()
  }

  const remove = async (m: Item) => {
    drop(m.ref)
    if ((await act('app.delete', { ref: m.ref })) !== undefined) pushUndoRef(t('common.deleted'), m.ref, memos.reload)
    else memos.reload()
  }

  const toPage = async (m: Item) => {
    const page = await act('note.create', { title: m.title ?? '', body: m.body ?? undefined })
    if (!page) return
    drop(m.ref)
    await act('app.delete', { ref: m.ref })
    toast(t('note.moved_to_page'), { level: 'ok' })
    onOpen(page.path)
  }

  const toTask = async (m: Item) => {
    const task = await act('app.capture', { kind: 'task', title: m.title ?? '', body: m.body ?? undefined })
    if (!task) return
    drop(m.ref)
    await act('app.delete', { ref: m.ref })
    toast(t('note.made_task'), { level: 'ok', onClick: () => go(taskRoute(task.ref)) })
  }

  const row = (m: Item) => (
    <React.Fragment key={m.ref}>
      {line(m)}
      {logOf === m.ref ? <MemoActivity memoRef={m.ref} /> : null}
    </React.Fragment>
  )

  const line = (m: Item) =>
    editing === m.ref ? (
      <div key={m.ref} data-memo={m.ref} className="flex min-h-10 items-center gap-3 rounded-md bg-selected px-3 py-1.5">
        <StickyNote className="size-4 shrink-0 text-ink2" />
        <InlineEdit value={m.title ?? ''} editing label={t('note.edit_memo')} onSave={(v) => void save(m, v)} onCancel={() => setEditing(null)} />
      </div>
    ) : (
      <ListRow
        key={m.ref}
        data-memo={m.ref}
        selected={highlight === m.ref}
        leading={<StickyNote className="size-4 text-ink2" />}
        title={m.title ?? ''}
        actions={
          <span className="flex items-center justify-end">
            <span className="text-meta text-ink2 group-hover:hidden group-focus-within:hidden">{ago(m.created_at)}</span>
            <span className="hidden items-center gap-0.5 group-hover:flex group-focus-within:flex">
              <IconButton size="sm" label={t('note.to_page')} onClick={() => void toPage(m)}>
                <FilePlus />
              </IconButton>
              <IconButton size="sm" label={t('note.to_task')} onClick={() => void toTask(m)}>
                <ListPlus />
              </IconButton>
              <IconButton size="sm" label={t('note.activity')} pressed={logOf === m.ref} onClick={() => setLogOf((v) => (v === m.ref ? null : m.ref))}>
                <History />
              </IconButton>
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

  return (
    <ScrollArea className="h-full">
      <div className="mx-auto flex max-w-page-read flex-col gap-4 px-8 py-6">
        <div>
          <h2 className="text-title font-semibold tracking-tight text-ink">{t('note.inbox')}</h2>
          <p className="mt-0.5 text-meta text-ink2">{t('note.inbox_desc')}</p>
        </div>
        <Input
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
              e.preventDefault()
              void add()
            } else if (e.key === 'Escape') setText('')
          }}
          icon={<Pencil />}
          placeholder={t('note.inbox_placeholder')}
          aria-label={t('note.inbox_placeholder')}
        />
        {memos.error ? (
          <ErrorLine onRetry={memos.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {memos.error}
          </ErrorLine>
        ) : !memos.data ? (
          <SkeletonList rows={6} />
        ) : (
          <Card className="p-1">
            {inbox.length ? inbox.map(row) : <EmptyState compact icon={<Inbox />} title={t('note.inbox_empty')} description={t('note.inbox_empty_desc')} />}
          </Card>
        )}
      </div>
    </ScrollArea>
  )
}

/** 이 메모를 누가 언제 바꿨나 (새것부터) */
function MemoActivity({ memoRef }: { memoRef: string }) {
  const t = useT()
  const d = useLatest('app.item', { ref: memoRef }, { scopes: ['memos'] })
  const items = d.data?.activity ?? []
  return (
    <section aria-label={t('note.activity')} data-memo-activity={memoRef} className="mb-1 ml-7 border-l border-line pl-2">
      {d.error && !d.data ? (
        <ErrorLine onRetry={d.reload} retryLabel={t('common.retry')}>
          {t('common.load_failed')}: {d.error}
        </ErrorLine>
      ) : !d.data ? (
        <SkeletonList rows={2} />
      ) : items.length ? (
        <ActivityList items={items} />
      ) : (
        <EmptyState compact icon={<History />} title={t('note.activity_empty')} />
      )}
    </section>
  )
}
