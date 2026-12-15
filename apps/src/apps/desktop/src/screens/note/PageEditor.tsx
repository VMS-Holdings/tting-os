// 페이지 하나: 큰 제목 + 마크다운 쓰기 / 미리보기, 그림 붙여넣기 · 끌어 놓기, 자동 저장, 「할 일로」와 이 페이지에서 만든 할 일
import { Banner, Button, EmptyState, ErrorLine, IconButton, Markdown, PaneHead, Popover, PopoverContent, PopoverTrigger, ScrollArea, Segmented, SkeletonList, toast } from '@tting-os/ui'
import { ChevronRight, History, ImagePlus, ListChecks, ListPlus } from 'lucide-react'
import * as React from 'react'
import { call, CallError, errorText, openUrl } from '../../api'
import { hhmm, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { ActivityList, noteActivityText } from '../../parts/activity'
import { TaskRow } from '../../parts/task'
import { toastMade } from '../../parts/to-task'
import { NoteToTask } from './NoteToTask'
import { taskLines } from './to-task'
import { insertAt } from './tree'

const SAVE_AFTER_MS = 700
const IMAGE_REF = /!\[[^\]]*\]\(([^)\s]+)\)/g

export interface EditorHandle {
  flush: () => Promise<void>
}

type Mode = 'write' | 'preview'
type SaveState = { kind: 'idle' } | { kind: 'saving' } | { kind: 'saved'; at: string } | { kind: 'conflict' }

function readBase64(f: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(String(r.result).replace(/^data:[^,]*,/, ''))
    r.onerror = () => reject(r.error)
    r.readAsDataURL(f)
  })
}

/** `a/b` 기준 상대 링크 → 페이지 경로 (`../c/page.md` · `./d/`) */
function linkedPage(base: string, href: string): string | null {
  if (/^[a-z]+:/i.test(href) || href.startsWith('#')) return null
  const parts = base ? base.split('/') : []
  for (const seg of href.replace(/\/?page\.md$/, '').split('/')) {
    if (!seg || seg === '.') continue
    if (seg === '..') parts.pop()
    else parts.push(seg)
  }
  return parts.join('/')
}

/** 방금 이름을 정해 만드는 중인 페이지. 경로가 정해지기 전에 친 글은 `created` 를 기다렸다가 그 페이지에만 저장한다 */
export interface FreshPage {
  title: string
  created: Promise<string | null>
}

export function PageEditor({
  path,
  fresh,
  crumbs,
  onOpen,
  ref,
}: {
  path: string | null
  fresh?: FreshPage
  crumbs: { path: string; title: string }[]
  onOpen: (key: string) => void
  ref: React.Ref<EditorHandle>
}) {
  const t = useT()
  const page = useLatest('note.get', { path: path ?? '' }, { skip: path === null })
  const [title, setTitle] = React.useState(fresh?.title ?? '')
  const [body, setBody] = React.useState('')
  const [mode, setMode] = React.useState<Mode>('write')
  const [state, setState] = React.useState<SaveState>({ kind: 'idle' })
  const [uploading, setUploading] = React.useState(0)
  const [showActivity, setShowActivity] = React.useState(false)
  const [toTask, setToTask] = React.useState<{ lines: string[]; picked: boolean } | null>(null)
  const made = useLatest('app.made_from', { kind: 'note', key: path ?? '' }, { skip: path === null, scopes: ['tasks', 'note'] }).data?.items ?? []
  const revision = React.useRef<string | null>(null)
  const dirty = React.useRef({ title: false, body: false })
  // 새 페이지에서 먼저 친 글이 뒤늦게 온 빈 본문에 덮이지 않게
  const typed = React.useRef(false)
  const created = fresh?.created
  const target = React.useCallback(async () => path ?? (await created) ?? null, [path, created])
  const latest = React.useRef({ title, body })
  latest.current = { title, body }
  const timer = React.useRef<ReturnType<typeof setTimeout> | null>(null)
  const saving = React.useRef<Promise<void> | null>(null)
  const area = React.useRef<HTMLTextAreaElement>(null)

  React.useEffect(() => {
    const p = page.data
    if (!p || dirty.current.title || dirty.current.body || (created && typed.current)) return
    setTitle(p.title)
    setBody(p.body)
    revision.current = p.revision
    setState(p.updated ? { kind: 'saved', at: p.updated } : { kind: 'idle' })
  }, [page.data, created])

  React.useLayoutEffect(() => {
    if (!created) return
    if (document.hasFocus()) area.current?.focus()
    // 옛 본문을 눌러 이름칸을 벗어났으면 사라진 그 자리로 초점이 풀린다
    const f = requestAnimationFrame(() => {
      if (document.hasFocus() && document.activeElement === document.body) area.current?.focus()
    })
    return () => cancelAnimationFrame(f)
  }, [created])

  const save = React.useCallback(
    async (force = false) => {
      if (timer.current) clearTimeout(timer.current)
      timer.current = null
      const to = await target()
      if (saving.current) await saving.current
      const d = dirty.current
      if (to === null || (!d.title && !d.body)) return
      const sent = { ...latest.current }
      dirty.current = { title: false, body: false }
      setState({ kind: 'saving' })
      const job = call('note.save', {
        path: to,
        ...(d.title ? { title: sent.title } : {}),
        ...(d.body ? { body: sent.body } : {}),
        ...(force || !revision.current ? {} : { revision: revision.current }),
      })
        .then((r) => {
          revision.current = r.revision
          setState({ kind: 'saved', at: r.updated })
        })
        .catch((e: unknown) => {
          dirty.current = { title: dirty.current.title || d.title, body: dirty.current.body || d.body }
          if (e instanceof CallError && e.code === 'conflict') setState({ kind: 'conflict' })
          else {
            setState({ kind: 'idle' })
            toast(t('common.error', { message: errorText(e) }), { level: 'error' })
          }
        })
      saving.current = job
      await job
      saving.current = null
    },
    [target, t],
  )

  React.useImperativeHandle(ref, () => ({ flush: () => save() }), [save])
  React.useEffect(() => () => void save(), [save])

  const changed = (field: 'title' | 'body', value: string) => {
    dirty.current[field] = true
    typed.current = true
    if (field === 'title') setTitle(value)
    else setBody(value)
    if (state.kind === 'conflict') return
    if (timer.current) clearTimeout(timer.current)
    timer.current = setTimeout(() => void save(), SAVE_AFTER_MS)
  }

  // 글이 길어지면 입력칸도 같이 길어진다 (바깥 칸이 스크롤)
  React.useLayoutEffect(() => {
    const el = area.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${el.scrollHeight}px`
  }, [body, mode])

  const addImages = async (files: File[]) => {
    const images = files.filter((f) => f.type.startsWith('image/'))
    if (!images.length) return
    const to = await target()
    if (to === null) return
    setUploading((n) => n + images.length)
    for (const f of images) {
      const data = await readBase64(f).catch(() => null)
      const r = data ? await act('note.add_image', { path: to, mime: f.type, data }) : undefined
      setUploading((n) => n - 1)
      if (!r) continue
      const el = area.current
      const alt = f.name.replace(/\.[^.]+$/, '').replace(/[[\]]/g, '')
      const caret = mode === 'write' && el && document.activeElement === el ? el.selectionStart : null
      const next = insertAt(latest.current.body, caret, `![${alt}](${r.src})`)
      changed('body', next.text)
      requestAnimationFrame(() => el?.setSelectionRange(next.cursor, next.cursor))
    }
  }

  const onFiles = (e: React.ClipboardEvent | React.DragEvent, files: FileList | undefined) => {
    const list = Array.from(files ?? [])
    if (!list.some((f) => f.type.startsWith('image/'))) return
    e.preventDefault()
    void addImages(list)
  }

  // 단추를 누르기 직전에 고른 글을 읽는다 (쓰기는 입력칸의 선택, 미리보기는 화면의 선택)
  const openToTask = async () => {
    const el = area.current
    const picked = mode === 'write' && el ? el.value.slice(el.selectionStart, el.selectionEnd) : (window.getSelection()?.toString() ?? '')
    await save()
    const sel = picked.trim() ? picked : null
    setToTask({ lines: taskLines(latest.current.body, sel), picked: !!sel })
  }

  const pick = React.useRef<HTMLInputElement>(null)
  const images = React.useMemo(() => [...body.matchAll(IMAGE_REF)].map((m) => m[1]!).filter((s) => !/^https?:/i.test(s)), [body])

  if (page.error && !page.data)
    return (
      <div className="p-6">
        <ErrorLine onRetry={page.reload} retryLabel={t('common.retry')}>
          {t('common.load_failed')}: {page.error}
        </ErrorLine>
      </div>
    )

  return (
    <div
      className="flex h-full min-h-0 flex-col"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes('Files')) e.preventDefault()
      }}
      onDrop={(e) => onFiles(e, e.dataTransfer.files)}
    >
      <PaneHead
        leading={
          <nav aria-label={t('note.pages')} className="flex min-w-0 flex-1 items-center gap-1 text-meta text-ink2">
            {crumbs.map((c) => (
              <React.Fragment key={c.path}>
                <button type="button" onClick={() => onOpen(c.path)} className="max-w-40 cursor-default truncate hover:text-ink">
                  {c.title}
                </button>
                <ChevronRight className="size-3 shrink-0" />
              </React.Fragment>
            ))}
            <span className="truncate text-ink">{title || page.data?.title}</span>
          </nav>
        }
        actions={
          <>
            <span className="shrink-0 text-meta text-ink2" aria-live="polite">
              {uploading ? t('note.uploading') : state.kind === 'saving' ? t('note.saving') : state.kind === 'saved' ? t('note.saved_at', { time: hhmm(state.at) }) : null}
            </span>
            {made.length ? (
              <Popover>
                <PopoverTrigger asChild>
                  <Button size="sm" variant="ghost" data-testid="note-made-tasks">
                    <ListChecks />
                    {t('note.made_tasks', { n: made.length })}
                  </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-inspector p-1">
                  {made.map((i) => (
                    <TaskRow key={i.ref} size="sm" item={i} />
                  ))}
                </PopoverContent>
              </Popover>
            ) : null}
            <Button size="sm" disabled={path === null || !page.data} onMouseDown={(e) => e.preventDefault()} onClick={() => void openToTask()} data-testid="note-to-task-open">
              <ListPlus />
              {t('tasks.to_task')}
            </Button>
            <IconButton label={t('note.activity')} pressed={showActivity} onClick={() => setShowActivity((v) => !v)}>
              <History />
            </IconButton>
            <IconButton label={t('note.add_image')} onClick={() => pick.current?.click()}>
              <ImagePlus />
            </IconButton>
            <input
              ref={pick}
              type="file"
              accept="image/png,image/jpeg,image/gif,image/webp"
              multiple
              hidden
              onChange={(e) => {
                void addImages(Array.from(e.currentTarget.files ?? []))
                e.currentTarget.value = ''
              }}
            />
            <Segmented<Mode>
              aria-label={t('note.write')}
              value={mode}
              onChange={setMode}
              options={[
                { value: 'write', label: t('note.write') },
                { value: 'preview', label: t('note.preview') },
              ]}
            />
          </>
        }
      />
      <div className="flex min-h-0 flex-1">
      <ScrollArea className="min-h-0 min-w-0 flex-1">
        <div className="mx-auto flex max-w-page-read flex-col gap-3 px-8 py-6">
          {state.kind === 'conflict' ? (
            <Banner
              tone="warn"
              title={t('note.conflict')}
              actions={
                <>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      dirty.current = { title: false, body: false }
                      typed.current = false
                      setState({ kind: 'idle' })
                      page.reload()
                    }}
                  >
                    {t('note.reload')}
                  </Button>
                  <Button size="sm" onClick={() => void save(true)}>
                    {t('note.overwrite')}
                  </Button>
                </>
              }
            />
          ) : null}
          {!page.data && !fresh ? (
            <SkeletonList rows={6} />
          ) : (
            <>
              <input
                value={title}
                onChange={(e) => changed('title', e.target.value)}
                onBlur={() => void save()}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                    e.preventDefault()
                    setMode('write')
                    requestAnimationFrame(() => area.current?.focus())
                  }
                }}
                placeholder={t('note.title_placeholder')}
                aria-label={t('note.title_placeholder')}
                className="w-full bg-transparent text-title font-semibold tracking-tight text-ink outline-none placeholder:text-ink2"
              />
              {mode === 'write' ? (
                <>
                  <textarea
                    ref={area}
                    value={body}
                    onChange={(e) => changed('body', e.target.value)}
                    onBlur={() => void save()}
                    onPaste={(e) => onFiles(e, e.clipboardData.files)}
                    onKeyDown={(e) => {
                      if ((e.metaKey || e.ctrlKey) && e.key === 's') {
                        e.preventDefault()
                        void save()
                      }
                    }}
                    placeholder={t('note.body_placeholder')}
                    aria-label={t('note.body_placeholder')}
                    className="min-h-scroll w-full resize-none overflow-hidden bg-transparent text-body leading-relaxed text-ink outline-none placeholder:text-ink2"
                  />
                  {images.length ? (
                    <div className="flex flex-wrap gap-2 border-t border-line pt-3">
                      {images.map((src) => (
                        <NoteImage key={src} path={path ?? ''} src={src} alt={src} thumb />
                      ))}
                    </div>
                  ) : null}
                </>
              ) : (
                <Markdown
                  className="min-h-scroll"
                  renderImage={(src, alt) => <NoteImage path={path ?? ''} src={src} alt={alt} />}
                  onLink={(href) => {
                    const target = linkedPage(path ?? '', href)
                    if (target !== null) onOpen(target)
                    else void openUrl(href)
                  }}
                >
                  {body}
                </Markdown>
              )}
            </>
          )}
        </div>
      </ScrollArea>
      {showActivity && path !== null ? <PageActivity path={path} /> : null}
      </div>
      {toTask && path !== null ? (
        <NoteToTask path={path} pageTitle={title || page.data?.title || ''} lines={toTask.lines} picked={toTask.picked} onClose={() => setToTask(null)} onDone={(items) => toastMade(items, t)} />
      ) : null}
    </div>
  )
}

/** 이 페이지를 누가 언제 바꿨나 (새것부터) */
function PageActivity({ path }: { path: string }) {
  const t = useT()
  const log = useLatest('note.activity', { path }, { scopes: ['note'] })
  const items = log.data?.items ?? []
  return (
    <aside aria-label={t('note.activity')} className="flex w-pane-sm shrink-0 flex-col border-l border-line">
      <PaneHead title={t('note.activity')} />
      <ScrollArea className="min-h-0 flex-1">
        <div className="px-1 py-2">
          {log.error && !log.data ? (
            <ErrorLine onRetry={log.reload} retryLabel={t('common.retry')}>
              {t('common.load_failed')}: {log.error}
            </ErrorLine>
          ) : !log.data ? (
            <SkeletonList rows={4} />
          ) : items.length ? (
            <ActivityList items={items} text={noteActivityText} />
          ) : (
            <EmptyState compact icon={<History />} title={t('note.activity_empty')} />
          )}
        </div>
      </ScrollArea>
    </aside>
  )
}

function NoteImage({ path, src, alt, thumb }: { path: string; src: string; alt: string; thumb?: boolean }) {
  const t = useT()
  const remote = /^https?:/i.test(src)
  const img = useLatest('note.image', { path, src }, { skip: remote })
  if (remote)
    return (
      <a
        href={src}
        onClick={(e) => {
          e.preventDefault()
          void openUrl(src)
        }}
        className="text-meta text-ink2 underline"
      >
        {t('note.remote_image', { src })}
      </a>
    )
  if (img.error) return <div className="text-meta text-danger">{t('note.image_missing', { src })}</div>
  if (!img.data) return <div className={thumb ? 'size-20 animate-pulse rounded-md bg-hover' : 'h-24 animate-pulse rounded-lg bg-hover'} />
  return thumb ? (
    <img src={img.data.url} alt={alt} className="h-20 max-w-40 rounded-md border border-line bg-panel object-contain" />
  ) : (
    <img src={img.data.url} alt={alt} className="my-2 max-w-full rounded-lg border border-line" />
  )
}
