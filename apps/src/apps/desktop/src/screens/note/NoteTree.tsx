// 왼쪽 페이지 트리: 펼치기 · 하위 페이지 추가 · 이름 바꾸기 · 옮기기 · 지우기 · 끌어 옮기기
import {
  AlertDialog,
  Button,
  cn,
  Dialog,
  DialogContent,
  IconButton,
  InlineEdit,
  Input,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  paneDragProps,
  ScrollArea,
  SidebarItem,
  SidebarSection,
  Spinner,
  toast,
  usePaneDrop,
} from '@tting-task-manager/ui'
import { CalendarRange, ChevronRight, FileText, Inbox, MoreHorizontal, Plus, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { NoteNode } from '../../api-types'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { ancestors, canDrop, type DropAt, dropAt, INBOX, moveTargets, SUMMARY, TRASH } from './tree'

const NOTE = 'note:'
/** 맨 위 단계로 옮기는 자리 (「페이지」 제목 줄) */
const TOP = 'top'

type Zone = 'before' | 'inside' | 'after'

export interface TreeOps {
  open: (key: string) => void
  /** 트리에서 경로가 바뀌거나 없어지기 전에 열린 편집을 저장한다 */
  flush: () => Promise<void>
  moved: (from: string, to: string) => void
  deleted: (path: string) => void
}

export function NoteTree({
  items,
  loading,
  selected,
  inboxCount,
  creating,
  setCreating,
  onCreate,
  reload,
  ops,
}: {
  items: NoteNode[]
  loading: boolean
  selected: string | undefined
  inboxCount: number
  creating: string | null
  setCreating: (parent: string | null) => void
  onCreate: (parent: string, title: string) => void
  reload: () => void
  ops: TreeOps
}) {
  const t = useT()
  const [open, setOpen] = React.useState<Set<string>>(() => new Set())
  const [renaming, setRenaming] = React.useState<string | null>(null)
  const [moving, setMoving] = React.useState<NoteNode | null>(null)
  const [deleting, setDeleting] = React.useState<NoteNode | null>(null)

  // 고른 페이지의 조상은 펼쳐 둔다
  React.useEffect(() => {
    if (!selected) return
    const up = ancestors(selected)
    if (up.some((p) => !open.has(p))) setOpen((s) => new Set([...s, ...up]))
  }, [selected, open])

  React.useEffect(() => {
    if (creating) setOpen((s) => new Set([...s, creating]))
  }, [creating])

  const toggle = (path: string) =>
    setOpen((s) => {
      const n = new Set(s)
      if (n.has(path)) n.delete(path)
      else n.add(path)
      return n
    })

  // Enter · Esc 로 이름칸이 사라질 때 blur 가 한 번 더 부르지 않게
  const naming = React.useRef(false)
  React.useLayoutEffect(() => {
    naming.current = creating !== null
  }, [creating])
  const finishName = (parent: string, title: string) => {
    if (!naming.current) return
    naming.current = false
    setCreating(null)
    if (title.trim()) onCreate(parent, title)
  }

  const rename = async (path: string, title: string) => {
    setRenaming(null)
    if (!title.trim()) return
    await ops.flush()
    if (await act('note.save', { path, title })) reload()
  }

  const move = async (path: string, at: DropAt) => {
    if (!canDrop(path, at)) return
    await ops.flush()
    const r = await act('note.move', { path, ...(at.parent ? { parent: at.parent } : {}), ...(at.before ? { before: at.before } : {}) })
    if (!r) return
    if (at.parent) setOpen((s) => new Set([...s, at.parent]))
    ops.moved(path, r.path)
    reload()
  }

  const remove = async (path: string) => {
    await ops.flush()
    if ((await act('note.delete', { path })) !== undefined) {
      ops.deleted(path)
      reload()
      toast(t('note.deleted'), { level: 'ok', onClick: () => ops.open(TRASH) })
    }
  }

  const RATIO: Record<Zone, number> = { before: 0, inside: 0.5, after: 1 }
  /** 마우스 아래의 자리: `<앞 · 안 · 뒤>:<페이지>` 이거나 맨 위 */
  const { ref: dropArea, zone: over } = usePaneDrop<HTMLDivElement>(
    true,
    (at, d) => {
      const from = d.open.slice(NOTE.length)
      if (at === TOP) return void move(from, { parent: '' })
      const [zone, path] = at.split(/:(.*)/s) as [Zone, string]
      void move(from, dropAt(items, path, RATIO[zone]))
    },
    (at, d) => {
      if (!d.open.startsWith(NOTE)) return null
      const under = document.elementFromPoint(at.x, at.y)
      if (under?.closest('[data-note-top]')) return TOP
      const line = under?.closest<HTMLElement>('[data-note-page]')
      const path = line?.dataset.notePage
      if (!line || path === undefined) return null
      const r = line.getBoundingClientRect()
      const ratio = (at.y - r.top) / Math.max(r.height, 1)
      const zone: Zone = ratio <= 0.25 ? 'before' : ratio >= 0.75 ? 'after' : 'inside'
      return canDrop(d.open.slice(NOTE.length), dropAt(items, path, RATIO[zone])) ? `${zone}:${path}` : null
    },
  )

  const newRow = (parent: string) => (
    <div className="py-0.5 pr-1 pl-6">
      <Input
        size="sm"
        autoFocus
        placeholder={t('note.new_page_placeholder')}
        aria-label={t('note.new_page_placeholder')}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
            e.preventDefault()
            finishName(parent, e.currentTarget.value)
          } else if (e.key === 'Escape') finishName(parent, '')
        }}
        onBlur={(e) => finishName(parent, e.currentTarget.value)}
      />
    </div>
  )

  const row = (n: NoteNode): React.ReactNode => {
    const expanded = open.has(n.path)
    const zone = (['before', 'inside', 'after'] as const).find((z) => over === `${z}:${n.path}`) ?? null
    return (
      <div key={n.path}>
        <div
          data-note-page={n.path}
          {...(renaming === n.path ? null : paneDragProps(NOTE + n.path, { title: n.title }))}
          onClick={() => ops.open(n.path)}
          onDoubleClick={() => setRenaming(n.path)}
          aria-current={selected === n.path ? 'page' : undefined}
          className={cn(
            'group flex h-7 cursor-default items-center gap-1 rounded-md border-y-2 border-transparent pr-1 text-sub',
            selected === n.path ? 'bg-selected font-medium text-ink' : 'text-ink2 hover:bg-hover hover:text-ink',
            zone === 'before' && 'border-t-accent',
            zone === 'after' && 'border-b-accent',
            zone === 'inside' && 'bg-accent-soft',
          )}
        >
          {n.children.length ? (
            <IconButton
              size="sm"
              noTooltip
              label={expanded ? t('note.collapse') : t('note.expand')}
              onClick={(e) => {
                e.stopPropagation()
                toggle(n.path)
              }}
            >
              <ChevronRight className={cn('transition-transform', expanded && 'rotate-90')} />
            </IconButton>
          ) : (
            <span className="size-6 shrink-0" />
          )}
          {n.icon ? <span className="w-5 shrink-0 text-center text-sub">{n.icon}</span> : <FileText className="size-4 shrink-0" />}
          {renaming === n.path ? (
            <InlineEdit value={n.title} editing label={t('note.rename')} onSave={(s) => void rename(n.path, s)} onCancel={() => setRenaming(null)} />
          ) : (
            <span className="min-w-0 flex-1 truncate">{n.title}</span>
          )}
          <span className="hidden shrink-0 items-center group-hover:flex group-focus-within:flex has-[[data-state=open]]:flex" onClick={(e) => e.stopPropagation()}>
            <IconButton size="sm" label={t('note.new_child')} onClick={() => setCreating(n.path)}>
              <Plus />
            </IconButton>
            <Menu>
              <MenuTrigger asChild>
                <IconButton size="sm" label={t('note.page_actions')}>
                  <MoreHorizontal />
                </IconButton>
              </MenuTrigger>
              <MenuContent>
                <MenuItem onSelect={() => setCreating(n.path)}>{t('note.new_child')}</MenuItem>
                <MenuItem onSelect={() => setRenaming(n.path)}>{t('note.rename')}</MenuItem>
                <MenuItem onSelect={() => setMoving(n)}>{t('note.move')}</MenuItem>
                <MenuSeparator />
                <MenuItem danger onSelect={() => setDeleting(n)}>
                  {t('common.delete')}
                </MenuItem>
              </MenuContent>
            </Menu>
          </span>
        </div>
        {expanded || creating === n.path ? (
          <div className="pl-3">
            {n.children.map(row)}
            {creating === n.path ? newRow(n.path) : null}
          </div>
        ) : null}
      </div>
    )
  }

  return (
    <>
      <ScrollArea className="min-h-0 flex-1">
        <div ref={dropArea} className="px-2 py-2">
          <SidebarSection>
            <SidebarItem icon={<Inbox />} active={selected === INBOX} count={inboxCount} onClick={() => ops.open(INBOX)}>
              {t('note.inbox')}
            </SidebarItem>
            <SidebarItem icon={<CalendarRange />} active={selected === SUMMARY} onClick={() => ops.open(SUMMARY)}>
              {t('note.summary')}
            </SidebarItem>
            <SidebarItem icon={<Trash2 />} active={selected === TRASH} onClick={() => ops.open(TRASH)}>
              {t('note.trash')}
            </SidebarItem>
          </SidebarSection>
          <div
            data-note-top
            className={cn('group mt-2 flex h-7 items-center justify-between rounded-md px-2.5', over === TOP && 'bg-accent-soft')}
          >
            <span className="text-meta font-medium text-ink2">{t('note.pages')}</span>
            <IconButton size="sm" label={t('note.new_page')} onClick={() => setCreating('')}>
              <Plus />
            </IconButton>
          </div>
          {loading && !items.length ? <Spinner className="mx-auto mt-3" label={t('common.loading')} /> : null}
          <div role="tree" aria-label={t('note.pages')}>
            {items.map(row)}
          </div>
          {creating === '' ? newRow('') : null}
        </div>
      </ScrollArea>
      <MoveDialog
        node={moving}
        items={items}
        onClose={() => setMoving(null)}
        onMove={(parent) => {
          const n = moving
          setMoving(null)
          if (n) void move(n.path, { parent })
        }}
      />
      <AlertDialog
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title={t('note.delete_title')}
        description={t('note.delete_body', { title: deleting?.title ?? '' })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => deleting && void remove(deleting.path)}
      />
    </>
  )
}

function MoveDialog({ node, items, onClose, onMove }: { node: NoteNode | null; items: NoteNode[]; onClose: () => void; onMove: (parent: string) => void }) {
  const t = useT()
  const [target, setTarget] = React.useState('')
  React.useEffect(() => setTarget(''), [node])
  const options = node ? moveTargets(items, node.path) : []
  const INDENT = ['pl-2', 'pl-6', 'pl-10', 'pl-14', 'pl-18']
  return (
    <Dialog open={!!node} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="sm"
        title={t('note.move_title', { title: node?.title ?? '' })}
        description={t('note.move_desc')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button variant="secondary" onClick={onClose}>
              {t('common.cancel')}
            </Button>
            <Button variant="primary" onClick={() => onMove(target)}>
              {t('note.move_confirm')}
            </Button>
          </>
        }
      >
        <ScrollArea className="max-h-scroll rounded-md border border-line">
          <div role="listbox" aria-label={t('note.move_desc')} className="p-1">
            {[{ path: '', title: t('note.move_root'), depth: 0 }, ...options].map((o) => (
              <button
                key={o.path || '@root'}
                type="button"
                role="option"
                aria-selected={target === o.path}
                onClick={() => setTarget(o.path)}
                className={cn(
                  'flex h-8 w-full cursor-default items-center gap-2 rounded-md pr-2 text-left text-sub',
                  INDENT[Math.min(o.depth, INDENT.length - 1)],
                  target === o.path ? 'bg-selected text-ink' : 'text-ink2 hover:bg-hover hover:text-ink',
                )}
              >
                <FileText className="size-4 shrink-0" />
                <span className="truncate">{o.title}</span>
              </button>
            ))}
          </div>
        </ScrollArea>
      </DialogContent>
    </Dialog>
  )
}
