// Note: `~/.tting/note/` 페이지 트리 + 마크다운 편집, 맨 위 고정 항목 받은 메모 · 정리 · 휴지통, 페이지 검색
import { Button, EmptyState, ErrorLine, Input } from '@tting-os/ui'
import { FileText, Plus, Search } from 'lucide-react'
import * as React from 'react'
import { ScreenHeader } from '../../parts/screen-header'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { InboxView } from './InboxView'
import { NoteTree, type TreeOps } from './NoteTree'
import { type EditorHandle, type FreshPage, PageEditor } from './PageEditor'
import { PageSearch } from './PageSearch'
import { SummaryView } from './SummaryView'
import { TrashView } from './TrashView'
import { ancestors, findNode, INBOX, rebase, SUMMARY, TRASH } from './tree'

/** 만드는 중이거나 막 만든 페이지. 이름을 정한 순간부터 편집칸은 이것 하나다 */
interface Fresh extends FreshPage {
  id: number
  parent: string
  /** 만들기 시작할 때 열려 있던 것. 새 페이지로 옮겨 가면 지운다 */
  from?: { key: string | undefined }
  path: string | null
}

export default function NoteScreen({ route, active }: ScreenProps) {
  const t = useT()
  const tree = useLatest('note.tree', {}, { active, scopes: ['note'] })
  const memos = useLatest('app.memos', {}, { active, scopes: ['memos'] })
  const [q, setQ] = React.useState('')
  const [creating, setCreating] = React.useState<string | null>(null)
  const editor = React.useRef<EditorHandle>(null)
  const items = tree.data?.items ?? []
  const [made, setMade] = React.useState<Fresh | null>(null)
  const madeRef = React.useRef<Fresh | null>(null)
  const setFresh = React.useCallback((f: Fresh | null) => {
    madeRef.current = f
    setMade(f)
  }, [])
  const landed = !!made?.path && route.key === made.path
  const fresh = made && (landed || (made.from && made.from.key === route.key)) ? made : null
  const shown = fresh ? (fresh.path ?? undefined) : (route.key ?? items[0]?.path)

  React.useEffect(() => {
    if (made && !fresh) setFresh(null)
    else if (made?.from && landed) setFresh({ ...made, from: undefined })
  }, [made, fresh, landed, setFresh])

  const open = React.useCallback(
    (key: string) => {
      if (madeRef.current?.path !== key) setFresh(null)
      go({ screen: 'note', key })
    },
    [setFresh],
  )

  const freshId = React.useRef(0)
  const create = async (parent: string, title: string) => {
    const id = ++freshId.current
    const created = act('note.create', { ...(parent ? { parent } : {}), title }).then((p) => p?.path ?? null)
    setFresh({ id, title: title.trim(), parent, created, from: { key: route.key }, path: null })
    const path = await created
    if (path) tree.reload()
    if (madeRef.current?.id !== id) return
    if (!path) return setFresh(null)
    setFresh({ ...madeRef.current, path })
    go({ screen: 'note', key: path })
  }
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

  const above = fresh && !fresh.path ? (fresh.parent ? [...ancestors(fresh.parent), fresh.parent] : []) : shown ? ancestors(shown) : []
  const crumbs = above.map((p) => ({ path: p, title: findNode(items, p)?.title ?? p }))

  const main = () => {
    if (fresh) return <PageEditor key={`new:${fresh.id}`} ref={editor} path={fresh.path} fresh={fresh} crumbs={crumbs} onOpen={open} />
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
      <ScreenHeader
        title={t('note.title')}
        description={t('note.description', { inbox: memos.data?.inbox.length ?? 0 })}
        actions={
          <Button onClick={() => setCreating('')}>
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
              onCreate={(parent, title) => void create(parent, title)}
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
