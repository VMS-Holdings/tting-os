// Note: `~/.tting/note/` 페이지 트리 + 마크다운 편집, 맨 위 고정 항목 받은 메모 · 정리 · 휴지통, 페이지 검색
import { Button, EmptyState, ErrorLine, Input, PageHeader } from '@tting-os/ui'
import { FileText, Plus, Search } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { InboxView } from './InboxView'
import { NoteTree, type TreeOps } from './NoteTree'
import { type EditorHandle, PageEditor } from './PageEditor'
import { PageSearch } from './PageSearch'
import { SummaryView } from './SummaryView'
import { TrashView } from './TrashView'
import { ancestors, findNode, INBOX, rebase, SUMMARY, TRASH } from './tree'

export default function NoteScreen({ route, active }: ScreenProps) {
  const t = useT()
  const tree = useLatest('note.tree', {}, { active, scopes: ['note'] })
  const memos = useLatest('app.memos', {}, { active, scopes: ['memos'] })
  const [q, setQ] = React.useState('')
  const [creating, setCreating] = React.useState<string | null>(null)
  const editor = React.useRef<EditorHandle>(null)
  const items = tree.data?.items ?? []
  const shown = route.key ?? items[0]?.path

  const open = React.useCallback((key: string) => go({ screen: 'note', key }), [])
  const ops: TreeOps = {
    open,
    flush: async () => {
      await editor.current?.flush()
    },
    moved: (from, to) => {
      if (shown && rebase(shown, from, to) !== shown) open(rebase(shown, from, to))
    },
    deleted: (path) => {
      if (shown === path || shown?.startsWith(`${path}/`)) go({ screen: 'note' })
    },
  }

  const crumbs = shown ? ancestors(shown).map((p) => ({ path: p, title: findNode(items, p)?.title ?? p })) : []

  const main = () => {
    if (shown === INBOX) return <InboxView highlight={route.ref} active={active} onOpen={open} />
    if (shown === SUMMARY) return <SummaryView date={route.date} active={active} />
    if (shown === TRASH) return <TrashView active={active} onOpen={open} />
    if (tree.error && !tree.data)
      return (
        <div className="p-6">
          <ErrorLine onRetry={tree.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tree.error}
          </ErrorLine>
        </div>
      )
    if (!tree.data) return null
    if (!shown)
      return (
        <EmptyState
          className="mt-24"
          icon={<FileText />}
          title={t('note.empty_title')}
          description={t('note.empty_desc')}
          action={
            <Button variant="primary" onClick={() => setCreating('')}>
              <Plus />
              {t('note.new_page')}
            </Button>
          }
        />
      )
    if (!findNode(items, shown)) return <EmptyState className="mt-24" icon={<FileText />} title={t('note.pick_page')} />
    return <PageEditor key={shown} ref={editor} path={shown} crumbs={crumbs} onOpen={open} />
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('note.title')}
        description={t('note.description', { inbox: memos.data?.inbox.length ?? 0 })}
        actions={
          <Button size="sm" variant="primary" onClick={() => setCreating('')}>
            <Plus />
            {t('note.new_page')}
          </Button>
        }
      />
      <div className="flex min-h-0 flex-1">
        <aside className="flex w-pane-sm shrink-0 flex-col border-r border-line">
          <div className="px-2 pt-2">
            <Input
              size="sm"
              type="search"
              value={q}
              onChange={(e) => setQ(e.target.value)}
              onKeyDown={(e) => e.key === 'Escape' && setQ('')}
              icon={<Search />}
              placeholder={t('note.search_placeholder')}
              aria-label={t('note.search_placeholder')}
            />
          </div>
          {q.trim() ? (
            <PageSearch q={q} active={active} />
          ) : (
            <NoteTree
              items={items}
              loading={tree.loading}
              selected={shown}
              inboxCount={memos.data?.inbox.length ?? 0}
              creating={creating}
              setCreating={setCreating}
              reload={tree.reload}
              ops={ops}
            />
          )}
        </aside>
        <main className="min-w-0 flex-1">{main()}</main>
      </div>
    </div>
  )
}
