// Note: vault `note/` 페이지 트리 + 마크다운 편집, 맨 위 고정 항목 받은 메모 · 정리
import { Button, EmptyState, ErrorLine, PageHeader, Select } from '@tting-os/ui'
import { FileText, Plus } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { go, type ScreenProps } from '../../shell/nav'
import { InboxView } from './InboxView'
import { NoteTree, type TreeOps } from './NoteTree'
import { type EditorHandle, PageEditor } from './PageEditor'
import { SummaryView } from './SummaryView'
import { ancestors, findNode, INBOX, rebase, SUMMARY } from './tree'

export default function NoteScreen({ route, active }: ScreenProps) {
  const t = useT()
  const vaults = useLatest('vault.list', {}, { active, scopes: ['vaults'] })
  const [vault, setVault] = React.useState<string | undefined>()
  const tree = useLatest('note.tree', vault ? { vault } : {}, { active, scopes: ['note'] })
  const memos = useLatest('app.memos', {}, { active, scopes: ['memos'] })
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

  const vaultList = vaults.data?.items ?? []
  const current = vault ?? tree.data?.vault
  const crumbs = shown ? ancestors(shown).map((p) => ({ path: p, title: findNode(items, p)?.title ?? p })) : []

  const main = () => {
    if (shown === INBOX) return <InboxView vault={vault} highlight={route.ref} active={active} onOpen={open} />
    if (shown === SUMMARY) return <SummaryView date={route.date} active={active} />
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
    return <PageEditor key={`${current}:${shown}`} ref={editor} vault={vault} path={shown} crumbs={crumbs} onOpen={open} />
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('note.title')}
        description={t('note.description', { inbox: memos.data?.inbox.length ?? 0 })}
        actions={
          <>
            {vaultList.length > 1 ? (
              <Select
                size="sm"
                aria-label={t('note.vault')}
                value={current}
                onValueChange={(v) => {
                  setVault(v)
                  go({ screen: 'note' })
                }}
                options={vaultList.map((x) => ({ value: x.name, label: x.title }))}
              />
            ) : null}
            <Button size="sm" variant="primary" onClick={() => setCreating('')}>
              <Plus />
              {t('note.new_page')}
            </Button>
          </>
        }
      />
      <div className="flex min-h-0 flex-1">
        <aside className="flex w-pane-sm shrink-0 flex-col border-r border-line">
          <NoteTree
            vault={vault}
            items={items}
            loading={tree.loading}
            selected={shown}
            inboxCount={memos.data?.inbox.length ?? 0}
            creating={creating}
            setCreating={setCreating}
            reload={tree.reload}
            ops={ops}
          />
        </aside>
        <main className="min-w-0 flex-1">{main()}</main>
      </div>
    </div>
  )
}
