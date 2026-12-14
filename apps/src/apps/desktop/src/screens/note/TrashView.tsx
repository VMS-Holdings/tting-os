// 휴지통: 지운 페이지(하위 페이지 포함)를 되살리거나 영구 삭제한다
import { AlertDialog, Button, Card, EmptyState, ErrorLine, IconButton, ListRow, ScrollArea, SkeletonList, toast } from '@tting-os/ui'
import { FileText, RotateCcw, Trash2, X } from 'lucide-react'
import * as React from 'react'
import type { NoteTrashItem } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'

type Confirm = { kind: 'purge'; item: NoteTrashItem } | { kind: 'empty' }

export function TrashView({ vault, active, onOpen }: { vault: string | undefined; active: boolean; onOpen: (path: string) => void }) {
  const t = useT()
  const v = vault ? { vault } : {}
  const trash = useLatest('note.trash', v, { active, scopes: ['note'] })
  const [confirm, setConfirm] = React.useState<Confirm | null>(null)
  const items = trash.data?.items ?? []

  const drop = (id: string) => trash.set((p) => p && { ...p, items: p.items.filter((x) => x.id !== id) })

  const restore = async (it: NoteTrashItem) => {
    const r = await act('note.restore', { ...v, id: it.id })
    if (!r) return
    drop(it.id)
    toast(r.to_top ? t('note.restored_to_top', { title: it.title }) : t('note.restored', { title: it.title }), { level: 'ok', onClick: () => onOpen(r.path) })
  }

  const run = async (c: Confirm) => {
    if (c.kind === 'purge') {
      if ((await act('note.purge', { ...v, id: c.item.id })) !== undefined) {
        drop(c.item.id)
        toast(t('note.purged'), { level: 'ok' })
      }
    } else if (await act('note.empty_trash', v)) {
      trash.set((p) => p && { ...p, items: [] })
      toast(t('note.trash_emptied'), { level: 'ok' })
    }
  }

  const row = (it: NoteTrashItem) => (
    <ListRow
      key={it.id}
      data-trash={it.id}
      leading={<span className="flex w-5 justify-center text-sub text-ink2">{it.icon ?? <FileText className="size-4" />}</span>}
      title={it.title}
      subtitle={[it.path ? t('note.trash_from', { path: it.path }) : null, it.pages > 1 ? t('note.trash_pages', { n: it.pages }) : null].filter(Boolean).join(' · ')}
      actions={
        <span className="flex items-center justify-end gap-1">
          <span className="text-meta text-ink2">{it.deleted_at ? ago(it.deleted_at) : ''}</span>
          <IconButton size="sm" label={t('note.restore')} onClick={() => void restore(it)}>
            <RotateCcw />
          </IconButton>
          <IconButton size="sm" label={t('note.purge')} onClick={() => setConfirm({ kind: 'purge', item: it })}>
            <X />
          </IconButton>
        </span>
      }
    />
  )

  return (
    <ScrollArea className="h-full">
      <div className="mx-auto flex max-w-page-read flex-col gap-4 px-8 py-6">
        <div className="flex items-end gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="text-title font-semibold tracking-tight text-ink">{t('note.trash')}</h2>
            <p className="mt-0.5 text-meta text-ink2">{t('note.trash_desc')}</p>
          </div>
          <Button size="sm" variant="secondary" disabled={!items.length} onClick={() => setConfirm({ kind: 'empty' })}>
            <Trash2 />
            {t('note.empty_trash')}
          </Button>
        </div>
        {trash.error ? (
          <ErrorLine onRetry={trash.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {trash.error}
          </ErrorLine>
        ) : !trash.data ? (
          <SkeletonList rows={4} />
        ) : (
          <Card className="p-1">{items.length ? items.map(row) : <EmptyState compact icon={<Trash2 />} title={t('note.trash_empty')} description={t('note.trash_empty_desc')} />}</Card>
        )}
      </div>
      <AlertDialog
        open={!!confirm}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={confirm?.kind === 'empty' ? t('note.empty_trash_title') : t('note.purge_title')}
        description={confirm?.kind === 'empty' ? t('note.empty_trash_body', { n: items.length }) : t('note.purge_body', { title: confirm?.kind === 'purge' ? confirm.item.title : '' })}
        confirmLabel={confirm?.kind === 'empty' ? t('note.empty_trash') : t('note.purge')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => confirm && void run(confirm)}
      />
    </ScrollArea>
  )
}
