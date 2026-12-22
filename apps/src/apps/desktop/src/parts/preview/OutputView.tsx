// 결과물 보기: 파일 탭 · 「열기」 · 「크게」, 왼쪽 보기, 오른쪽 코멘트 칸(이 결과물 | 할 일 전체 · 고치기 · 지우기 · 모아 보내기)
import {
  Button,
  CommentItem,
  CountBadge,
  DragTabs,
  EmptyState,
  IconButton,
  Menu,
  MenuContent,
  MenuItem,
  MenuLabel,
  MenuSeparator,
  MenuTrigger,
  type PaneDragProps,
  PaneHead,
  ResizeHandle,
  ScrollArea,
  Segmented,
  Split,
  SplitPanel,
  Textarea,
  toast,
} from '@tting-task-manager/ui'
import { Braces, ChevronDown, ExternalLink, FileCode, FileImage, FileText, FileType, ListX, Maximize2, Minimize2, MousePointerClick, Send, X } from 'lucide-react'
import * as React from 'react'
import { openPreview } from '../../api'
import type { Preview, PreviewComment, Run } from '../../api-types'
import { useT } from '../../i18n'
import { runLetters } from '../../screens/rooms/runs'
import { act, useLatest } from '../../shell/data'
import { pushUndo } from '../../shell/undo'
import { makerOf, ordered, type Pick, previewOf, quoteGone, splitByMaker, stateOf, unsentOf } from './outputs'
import { shotsFor } from './snap'
import { Viewer } from './viewers'
import { setWide, useWide } from './wide'

export const kindIcon = (k: Preview['kind']) => (k === 'html' ? <FileCode /> : k === 'pdf' ? <FileType /> : k === 'image' ? <FileImage /> : k === 'code' ? <Braces /> : <FileText />)

/** 「Run A」 · 「할 일 대화」 */
export function useWho(runs: readonly Run[]): (p: Preview | undefined) => string {
  const t = useT()
  const letters = React.useMemo(() => runLetters([...runs]), [runs])
  return React.useCallback((p) => (p?.run_id ? t('chat.run_label', { n: letters.get(p.run_id) ?? '?' }) : t('chat.task_chat')), [t, letters])
}

export function OutputView({
  task,
  items,
  value,
  onChange,
  runs,
  active,
  onSent,
  showMaker,
  widens = true,
  dragOf,
}: {
  task: string
  items: Preview[]
  value: string | null
  onChange: (id: string) => void
  runs: Run[]
  active: boolean
  onSent?: () => void
  /** 파일 탭에 만든 곳을 함께 보인다 (할 일 전체의 결과물) */
  showMaker?: boolean
  /** 「크게」를 둔다 (할 일 방에서만 접을 것이 있다) */
  widens?: boolean
  /** 탭을 끌어 칸에 놓으면 거기에 열린다 (할 일 전체의 결과물 칸) */
  dragOf?: (p: Preview) => PaneDragProps
}) {
  const t = useT()
  const wide = useWide()
  const list = React.useMemo(() => ordered(items), [items])
  const current = list.find((p) => p.id === value) ?? list[0]
  const comments = useLatest('preview.comments', { task }, { active, scopes: ['previews'] })
  const all = comments.data?.items ?? []
  const who = useWho(runs)
  // 만든 곳이 둘 넘을 때만 탭에 적는다
  const byMaker = !!showMaker && new Set(list.map(makerOf)).size > 1

  /** 목록에서만 내린다. 파일은 그대로 있고 되돌릴 수 있다 */
  const takeDown = async (id: string) => {
    if ((await act('preview.hide', { id })) !== undefined) pushUndo(t('chat.output_taken_down'), () => act('preview.show', { id }))
  }

  if (!current) return <EmptyState className="h-full" icon={<FileText />} title={t('chat.outputs_none')} description={t('chat.outputs_none_hint')} />
  return (
    <div className="flex h-full min-h-0 flex-col bg-bg" data-testid="output-view">
      <PaneHead
        leading={
          <div className="no-scrollbar min-w-0 overflow-x-auto">
            <DragTabs
              aria-label={t('chat.outputs')}
              value={current.id}
              onChange={onChange}
              tabs={list.map((p) => ({
                value: p.id,
                title: `${p.path} · ${who(p)}`,
                testid: 'output-tab',
                drag: dragOf?.(p),
                label: (
                  <>
                    {kindIcon(p.kind)}
                    <span className="max-w-48 truncate">{p.name}</span>
                    {byMaker ? <span className="text-min font-normal text-ink2">{who(p)}</span> : null}
                    <CountBadge n={unsentOf(all.filter((c) => c.preview_id === p.id)).length} tone="accent" />
                  </>
                ),
              }))}
            />
          </div>
        }
        actions={
          <>
            <Button size="sm" variant="ghost" onClick={() => void openPreview(current.id).then((ok) => ok || toast(current.path))}>
              <ExternalLink />
              {t('chat.output_open')}
            </Button>
            {widens ? (
              <Button size="sm" variant="ghost" aria-pressed={wide} onClick={() => setWide(!wide)} data-testid="output-wide">
                {wide ? <Minimize2 /> : <Maximize2 />}
                {t(wide ? 'chat.output_narrow' : 'chat.output_wide')}
              </Button>
            ) : null}
            <IconButton label={t('chat.output_take_down')} size="sm" onClick={() => void takeDown(current.id)} data-testid="output-take-down">
              <ListX />
            </IconButton>
          </>
        }
      />
      <Body key={current.id} task={task} preview={current} items={list} all={all} runs={runs} active={active} who={who} reload={comments.reload} onSent={onSent} />
    </div>
  )
}

const STACK_BELOW = 600

function Body({
  task,
  preview,
  items,
  all,
  runs,
  active,
  who,
  reload,
  onSent,
}: {
  task: string
  preview: Preview
  items: Preview[]
  all: PreviewComment[]
  runs: Run[]
  active: boolean
  who: (p: Preview | undefined) => string
  reload: () => void
  onSent?: () => void
}) {
  const t = useT()
  const [pick, setPick] = React.useState<Pick | null>(null)
  const [editing, setEditing] = React.useState<PreviewComment | null>(null)
  const [body, setBody] = React.useState('')
  const [scope, setScope] = React.useState<'file' | 'all'>('file')
  const [focus, setFocus] = React.useState<{ n: number; at: number } | null>(null)
  const [text, setText] = React.useState<string | null>(null)
  const [busy, setBusy] = React.useState(false)
  const mine = React.useMemo(() => all.filter((c) => c.preview_id === preview.id), [all, preview.id])
  const shown = scope === 'all' ? all : mine
  const unsent = unsentOf(shown)
  const addressed = React.useMemo(() => new Set<number>(), [])
  const onText = React.useCallback((s: string | null) => setText(s), [])
  // 보기와 코멘트를 나란히 둘 폭(320 + 240)이 안 되면 코멘트를 아래로 내린다
  const box = React.useRef<HTMLDivElement>(null)
  const [stack, setStack] = React.useState(false)
  React.useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const ro = new ResizeObserver(() => setStack(el.clientWidth < STACK_BELOW))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  const choose = (p: Pick) => {
    setEditing(null)
    setPick(p)
  }
  const save = async () => {
    const b = body.trim()
    if (!b) return
    const r = editing ? await act('preview.edit', { id: editing.id, body: b }) : pick ? await act('preview.add', { preview: preview.id, ...pick, body: b }) : undefined
    if (!r) return
    setBody('')
    setPick(null)
    setEditing(null)
    reload()
  }
  const addText = async (at: [number, number], b: string) => {
    const r = await act('preview.add', {
      preview: preview.id,
      rect: [at[0], at[1], 0, 0],
      mark: 'text',
      body: b,
    })
    if (r) reload()
    return !!r
  }
  const send = async (to: 'maker' | 'chat' | `run:${string}`) => {
    if (!unsent.length || busy) return
    setBusy(true)
    const shots = await shotsFor(unsent, items).catch(() => [])
    const r = await act('preview.send', {
      task,
      to,
      ids: unsent.map((c) => c.id),
      ...(shots.length ? { shots } : {}),
    })
    setBusy(false)
    if (!r) return
    toast(t('chat.comments_sent', { n: r.sent }), { level: 'ok' })
    reload()
    onSent?.()
  }
  const target = (c: PreviewComment) =>
    c.quote
      ? `${c.page ? `${t('chat.target_page', { n: c.page })} ` : ''}“${c.quote}”`
      : c.anchor
        ? c.anchor.startsWith('css:')
          ? c.anchor.slice(4).split(' > ').pop()
          : c.anchor.startsWith('L')
            ? c.anchor
            : `#${c.anchor}`
        : c.mark === 'text'
          ? t('chat.target_text')
          : c.mark === 'pin'
            ? t('chat.target_point')
            : c.rect
              ? `${c.page ? `${t('chat.target_page', { n: c.page })} ` : ''}${t('chat.target_region')}`
              : undefined
  const pickLabel = (p: Pick) =>
    target({
      ...p,
      n: 0,
      id: '',
      body: '',
      run_id: null,
      anchor: p.anchor ?? null,
      quote: p.quote ?? null,
      sent_at: null,
      created_at: '',
    } as PreviewComment)
  const split = splitByMaker(unsent, items)
  const runLabel = (key: string) => (key === 'chat' ? t('chat.task_chat') : who({ run_id: key.slice(4) } as Preview))
  const makers = [...split.entries()].map(([k, n]) => `${runLabel(k)} ${n}`).join(' · ')
  const sendLabel =
    split.size > 1
      ? t('chat.send_comments_maker', { n: unsent.length })
      : t('chat.send_comments_to', {
          n: unsent.length,
          to: runLabel([...split.keys()][0] ?? makerOf(preview)),
        })
  const hint =
    preview.kind === 'doc' || preview.kind === 'code'
      ? 'chat.comment_hint_doc'
      : preview.kind === 'html'
        ? 'chat.comment_hint_html'
        : preview.kind === 'pdf'
          ? 'chat.comment_hint_pdf'
          : 'chat.comment_hint_image_rect'
  const writing = !!pick || !!editing

  return (
    <div ref={box} className="flex min-h-0 flex-1">
      <Split key={stack ? 'stack' : 'side'} orientation={stack ? 'vertical' : 'horizontal'} className="min-h-0 flex-1" storageKey={stack ? 'output-view-stack' : 'output-view'}>
        <SplitPanel id="view" minSize={stack ? 160 : 320}>
          <div className="flex h-full min-h-0 flex-col">
            <div className="shrink-0 truncate border-b border-line bg-bg px-3 py-1 font-mono text-min text-ink2" title={preview.path}>
              {preview.path} · {who(preview)}
            </div>
            <div className="min-h-0 flex-1">
              <Viewer preview={preview} comments={mine} pick={pick} onPick={choose} onAddText={addText} focus={focus} onText={onText} active={active} />
            </div>
          </div>
        </SplitPanel>
        <ResizeHandle label={t('chat.resize')} />
        <SplitPanel id="comments" defaultSize={stack ? 260 : 300} minSize={stack ? 160 : 240} maxSize={560} groupResizeBehavior="preserve-pixel-size">
          <div className="flex h-full min-h-0 flex-col bg-bg" data-testid="output-comments">
            <PaneHead
              title={t('chat.comments')}
              count={shown.length}
              actions={
                <Segmented
                  aria-label={t('chat.comment_scope')}
                  value={scope}
                  onChange={setScope}
                  options={[
                    { value: 'file', label: t('chat.comment_scope_file') },
                    { value: 'all', label: t('chat.comment_scope_all') },
                  ]}
                />
              }
            />
            <ScrollArea className="flex-1">
              <div className="flex flex-col p-1.5">
                {shown.length === 0 ? (
                  <EmptyState compact icon={<MousePointerClick />} title={t('chat.no_comments')} description={t(hint)} />
                ) : (
                  shown.map((c) => {
                    const st = stateOf(c, addressed)
                    const p = previewOf(c, items)
                    return (
                      <CommentItem
                        key={c.id}
                        n={c.n}
                        file={scope === 'all' ? p?.name : undefined}
                        target={target(c)}
                        flag={c.preview_id === preview.id && st !== 'draft' && quoteGone(c, text) ? t('chat.comment_gone') : undefined}
                        body={c.body}
                        state={st}
                        stateLabel={
                          st === 'sent' && c.sent_to
                            ? t('chat.comment_sent_to', {
                                to: c.sent_to.startsWith('run:') ? runLabel(c.sent_to) : t('chat.task_chat'),
                              })
                            : t(`chat.comment_${st}`)
                        }
                        note={c.answer ?? undefined}
                        noteBy={c.answer ? (c.sent_to?.startsWith('run:') ? runLabel(c.sent_to) : t('chat.task_chat')) : undefined}
                        selected={focus?.n === c.n}
                        actions={
                          st === 'draft' ? (
                            <>
                              <button
                                type="button"
                                className="cursor-default hover:text-ink hover:underline"
                                onClick={(e) => {
                                  e.stopPropagation()
                                  setPick(null)
                                  setEditing(c)
                                  setBody(c.body)
                                }}
                              >
                                {t('chat.comment_edit')}
                              </button>
                              <button
                                type="button"
                                className="cursor-default hover:text-ink hover:underline"
                                onClick={(e) => {
                                  e.stopPropagation()
                                  void act('preview.remove', { id: c.id }).then((r) => r && reload())
                                }}
                              >
                                {t('common.delete')}
                              </button>
                            </>
                          ) : undefined
                        }
                        onClick={() => setFocus({ n: c.n, at: Date.now() })}
                      />
                    )
                  })
                )}
              </div>
            </ScrollArea>
            <div className="flex shrink-0 flex-col gap-2 border-t border-line p-3">
              {writing ? (
                <>
                  <div className="flex items-center gap-1.5 text-meta text-ink2">
                    <span className="shrink-0">{editing ? t('chat.comment_editing', { n: editing.n }) : t('chat.comment_new')}</span>
                    <span className="min-w-0 flex-1 truncate font-mono">{editing ? target(editing) : pick ? pickLabel(pick) : null}</span>
                    <button
                      type="button"
                      aria-label={t('common.cancel')}
                      className="cursor-default rounded-sm p-0.5 hover:bg-hover hover:text-ink"
                      onClick={() => {
                        setPick(null)
                        setEditing(null)
                      }}
                    >
                      <X className="size-3.5" />
                    </button>
                  </div>
                  <Textarea
                    rows={3}
                    autoFocus
                    value={body}
                    placeholder={t('chat.comment_placeholder')}
                    onChange={(e) => setBody(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void save()
                      if (e.key === 'Escape') (setPick(null), setEditing(null))
                    }}
                    data-testid="comment-body"
                  />
                  <div className="flex justify-end">
                    <Button size="sm" disabled={!body.trim()} onClick={() => void save()} data-testid="add-comment">
                      {editing ? t('common.save') : t('chat.add_comment')}
                    </Button>
                  </div>
                </>
              ) : (
                <p className="text-meta text-ink2">{t(hint)}</p>
              )}
              {unsent.length ? (
              <div className="flex">
                <Button
                  className="min-w-0 flex-1 rounded-r-none"
                  variant="primary"
                  size="sm"
                  disabled={!unsent.length || busy}
                  onClick={() => void send('maker')}
                  data-testid="send-comments"
                >
                  <Send />
                  <span className="truncate">{sendLabel}</span>
                </Button>
                <Menu>
                  <MenuTrigger asChild>
                    <Button
                      className="rounded-l-none border-l border-bg px-2"
                      variant="primary"
                      size="sm"
                      disabled={!unsent.length || busy}
                      aria-label={t('chat.send_menu')}
                      data-testid="send-menu"
                    >
                      <ChevronDown />
                    </Button>
                  </MenuTrigger>
                  <MenuContent align="end" className="w-72">
                    <MenuLabel>{t('chat.send_where', { n: unsent.length })}</MenuLabel>
                    <MenuItem onSelect={() => void send('maker')}>
                      <div className="flex min-w-0 flex-col">
                        <span>{t('chat.send_to_maker')}</span>
                        <span className="truncate text-min text-ink2">{makers}</span>
                      </div>
                    </MenuItem>
                    <MenuSeparator />
                    {[...runs]
                      .sort((a, b) => a.started_at.localeCompare(b.started_at))
                      .map((r) => (
                        <MenuItem key={r.id} onSelect={() => void send(`run:${r.id}`)}>
                          {t('chat.send_to_all', {
                            to: runLabel(`run:${r.id}`),
                          })}
                        </MenuItem>
                      ))}
                    <MenuItem onSelect={() => void send('chat')}>{t('chat.send_to_all', { to: t('chat.task_chat') })}</MenuItem>
                  </MenuContent>
                </Menu>
              </div>
              ) : null}
            </div>
          </div>
        </SplitPanel>
      </Split>
    </div>
  )
}
