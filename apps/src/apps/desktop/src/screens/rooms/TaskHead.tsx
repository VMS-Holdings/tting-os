// 할 일 작업대 왼쪽 위: 제목 · 지금 표시, 붙은 정보(TaskMeta 와 같은 차례, 여기서는 고칠 수 있다), 동작 줄, 설명, 이어서 합친 할 일 · 지켜보기 · 참고 · 댓글 · 활동, 끝낼지 묻는 배너.
// 제목 · 동작 줄 · 배너는 늘 보이고 나머지는 한 줄로 스크롤한다
import {
  Banner,
  Button,
  Dialog,
  DialogContent,
  ErrorLine,
  Field,
  IconButton,
  Input,
  KeyValue,
  ListRow,
  MarkdownArea,
  Menu,
  MenuContent,
  MenuItem,
  MenuLabel,
  MenuTrigger,
  Skeleton,
  Status,
  cn,
} from '@tting-task-manager/ui'
import { ArrowRightLeft, ExternalLink, FileStack, Mail, NotebookPen, Pencil, RefreshCw, Sparkles, Trash2 } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import { type Item, type ItemDetail, type LiveKind, TASK_STATUSES, type TaskOrigin, type TaskStatus } from '../../api-types'
import { ago, type MsgKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { ActivityList } from '../../parts/activity'
import { DeleteTaskDialog } from '../../parts/delete'
import { FilesButton } from '../../parts/files'
import { shownStatus } from '../../parts/shown-status'
import { assigneeOf } from '../../parts/people'
import { LiveBadge, moveTask, PriorityName, statusLabel, StatusIcon, StatusName, TaskRef, TidyBadge, tidyAgain, tidyOf, updateTask } from '../../parts/task'
import { AssigneeField, DueField, type FieldPatch, ProjectField } from '../../parts/task-fields'
import { isLocalSource, projectOf, sourceName, topicOf } from '../../parts/task-source'
import { WorkPlaceLine } from '../../parts/work-place'
import { taskDesc, useDraft } from './task-desc'
import { DraftActions, TaskDescription } from './TaskDescription'
import { TaskTitle } from './TaskTitle'

const WATCH_STATES: Record<string, MsgKey> = { wait: 'trigger.state_wait', pause: 'trigger.state_pause', done: 'trigger.state_done' }

/** 설명 아래에 더 있다는 것이 보이게 남기는 높이 (px) */
const PEEK = 32

export function TaskHead({
  detail,
  live,
  waits = false,
  error,
  reload,
  compact,
  outputs,
  fill,
  onItem,
  onContent,
}: {
  detail?: ItemDetail
  live?: LiveKind
  /** 승인 · 결과 확인을 기다린다 */
  waits?: boolean
  error: string | null
  reload: () => void
  compact?: boolean
  /** 이 할 일의 결과물 수와 여는 곳 */
  outputs?: { n: number; open: () => void }
  /** 대화를 숨겼다: 설명이 남은 높이를 다 쓴다 */
  fill?: boolean
  /** 설명을 저장했다: 다시 읽기 전에도 새 글을 보인다 */
  onItem: (item: Item) => void
  /** 설명까지 스크롤 없이 보이는 데 드는 높이 (px) */
  onContent: (px: number) => void
}) {
  const t = useT()
  const root = React.useRef<HTMLDivElement>(null)
  const writing = !!useDraft(taskDesc, detail?.item.ref ?? '')
  const [editing, setEditing] = React.useState(false)
  const [confirmDelete, setConfirmDelete] = React.useState(false)
  const parts = detail ? partsOf(detail) : []
  const more = parts.length > 0
  const finishAsk = !!detail?.item.meta.finish_ask && detail.item.status !== 'done'

  const measured = React.useRef(onContent)
  measured.current = onContent
  React.useLayoutEffect(() => {
    if (!root.current) return
    const fixed = [...root.current.querySelectorAll('[data-fits]')]
    const ro = new ResizeObserver(() => measured.current(fixed.reduce((sum, c) => sum + c.getBoundingClientRect().height, more ? PEEK : 0)))
    fixed.forEach((c) => ro.observe(c))
    return () => ro.disconnect()
  }, [!detail, finishAsk, more])

  if (error && !detail) return <ErrorLine className="p-4" onRetry={reload} retryLabel={t('common.retry')}>{error}</ErrorLine>
  if (!detail)
    return (
      <div className="flex flex-col gap-2 p-4">
        <Skeleton className="h-5 w-2/3" />
        <Skeleton className="h-4 w-1/3" />
      </div>
    )
  const { item } = detail
  const ref = item.ref
  // 소속은 프로젝트, 없으면 주제 (task-source 의 belongsIn)
  const topic = projectOf(item) ? null : topicOf(item)

  const shown = shownStatus(item.status, waits)
  const move = (status: TaskStatus) => void moveTask(item, status, waits).then(reload)
  const save = (patch: FieldPatch) => void updateTask(item, patch).then(reload)

  return (
    <div ref={root} data-task-head className="@container flex h-full min-h-0 flex-col">
      <div data-fits className="flex shrink-0 items-start gap-2 px-4 pt-3 pb-1">
        <TaskTitle item={item} compact={compact} onSaved={onItem} />
        <TidyBadge item={item} />
        <LiveBadge kind={live} />
      </div>
      <div data-testid="task-head-scroll" className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        <div className={cn('flex flex-col', fill && 'min-h-full')}>
          <div data-fits className="px-4 pb-1">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-meta text-ink2">
              <StatusName status={shown} />
              <PriorityName priority={item.priority_level} />
              <span data-task-fields className="-mx-1.5 flex flex-wrap items-center">
                <AssigneeField value={assigneeOf(item)} source={item.source} onChange={(assignee) => save({ assignee })} />
                <DueField value={item.due} status={item.status} source={item.source} onChange={(due) => save({ due })} />
                <ProjectField value={item.project} workspace={item.workspace} source={item.source} onChange={(project) => save({ project })} />
              </span>
              {topic ? <span>{topic}</span> : null}
              {detail.origin ? <OriginLink origin={detail.origin} /> : null}
              {item.url ? (
                <button type="button" className="inline-flex cursor-default items-center gap-1 hover:text-ink" onClick={() => void openUrl(item.url!)}>
                  <ExternalLink className="size-3" />
                  {isLocalSource(item.source) ? t('tasks.open_web') : sourceName(item.source)}
                </button>
              ) : null}
              <TaskRef value={ref} />
            </div>
            <WorkPlaceLine task={ref} className="mt-1" />
          </div>
          <div data-fits data-task-actions className="sticky top-0 z-10 flex flex-wrap items-center gap-1 border-b border-line bg-bg px-3 py-1">
            <Menu>
              <MenuTrigger asChild>
                <Button size="sm" variant="ghost">
                  <ArrowRightLeft />
                  {t('chat.move')}
                </Button>
              </MenuTrigger>
              <MenuContent align="start">
                <MenuLabel>{t('common.move_to')}</MenuLabel>
                {TASK_STATUSES.map((s) => (
                  <MenuItem key={s} disabled={s === shown} onSelect={() => move(s)}>
                    <StatusIcon status={s} />
                    {statusLabel(s)}
                  </MenuItem>
                ))}
              </MenuContent>
            </Menu>
            {tidyOf(item)?.state === 'failed' ? (
              <Button size="sm" variant="ghost" onClick={() => void tidyAgain(item).then(reload)}>
                <Sparkles />
                {t('tasks.tidy_again')}
              </Button>
            ) : null}
            <Button size="sm" variant="ghost" onClick={() => setEditing(true)}>
              <Pencil />
              {t('common.edit')}
            </Button>
            {detail.watch ? (
              <Button size="sm" variant="ghost" onClick={() => void act('watch.check_now', { id: detail.watch!.id }).then(reload)}>
                <RefreshCw />
                {t('chat.gather_now')}
              </Button>
            ) : null}
            {outputs ? (
              <Button size="sm" variant="ghost" onClick={outputs.open} data-testid="task-outputs">
                <FileStack />
                {t('chat.outputs_n', { n: outputs.n })}
              </Button>
            ) : null}
            <FilesButton task={ref} />
            <span className="flex-1" />
            {writing ? <DraftActions store={taskDesc} id={ref} onSaved={onItem} /> : null}
            <IconButton label={t('common.delete')} size="sm" onClick={() => setConfirmDelete(true)}>
              <Trash2 />
            </IconButton>
          </div>
          <div data-fits className="flex flex-1 flex-col px-4 py-2">
            <TaskDescription item={item} onSaved={onItem} />
          </div>
          {parts.map((p) => (
            <TaskPart key={p} part={p} detail={detail} />
          ))}
        </div>
      </div>
      {finishAsk ? (
        <div data-fits className="shrink-0 px-4 py-1">
          <Banner
            tone="accent"
            title={t('chat.finish_ask')}
            actions={
              <Button size="sm" variant="primary" onClick={() => void act('app.finish', { ref }).then((r) => r && reload())}>
                {t('common.done')}
              </Button>
            }
          >
            {t('chat.finish_ask_hint')}
          </Banner>
        </div>
      ) : null}
      <EditDialog open={editing} onOpenChange={setEditing} detail={detail} onSaved={reload} />
      <DeleteTaskDialog item={confirmDelete ? item : null} onClose={() => setConfirmDelete(false)} onDeleted={() => go({ screen: 'rooms' })} />
    </div>
  )
}

/** 「할 일로」 만든 할 일에서 원문(메일 · 노트 페이지)으로 돌아간다 */
function OriginLink({ origin }: { origin: TaskOrigin }) {
  const t = useT()
  if (origin.kind === 'memo' || !origin.key) return null
  const title = origin.title || t('tasks.untitled')
  if (origin.kind === 'note' && origin.gone) return <span data-testid="task-origin">{t('tasks.origin_note_gone', { title })}</span>
  const to = origin.kind === 'mail' ? ({ screen: 'mail', tab: 'received', key: origin.key } as const) : ({ screen: 'note', key: origin.key } as const)
  return (
    <button type="button" data-testid="task-origin" aria-label={t(origin.kind === 'mail' ? 'tasks.origin_mail' : 'tasks.origin_note', { title })} className="inline-flex min-w-0 cursor-default items-center gap-1 hover:text-ink" onClick={() => go(to)}>
      {origin.kind === 'mail' ? <Mail className="size-3 shrink-0" /> : <NotebookPen className="size-3 shrink-0" />}
      <span className="max-w-56 truncate">{title}</span>
    </button>
  )
}

const PARTS = ['merged', 'watch', 'refs', 'comments', 'activity'] as const
type Part = (typeof PARTS)[number]
const PART_NAMES: Record<Part, MsgKey> = {
  merged: 'chat.part_merged',
  watch: 'chat.part_watch',
  refs: 'chat.part_refs',
  comments: 'chat.part_comments',
  activity: 'chat.part_activity',
}

const countOf = (d: ItemDetail, p: Part) => (p === 'merged' ? d.merged_from.length : p === 'watch' ? undefined : d[p].length)

/** 설명 아래에 이어 붙일 것. 빈 것은 보이지 않는다 */
const partsOf = (d: ItemDetail) => PARTS.filter((p) => (p === 'watch' ? !!d.watch : countOf(d, p)))

function TaskPart({ part, detail }: { part: Part; detail: ItemDetail }) {
  const t = useT()
  const n = countOf(detail, part)
  const id = React.useId()
  return (
    <section aria-labelledby={id} data-task-part={part} className="border-t border-line px-4 py-2">
      <h2 id={id} className="flex h-6 items-center gap-1.5 text-meta font-medium text-ink2">
        {t(PART_NAMES[part])}
        {n === undefined ? null : <span className="tabular-nums">{n}</span>}
      </h2>
      <PartBody part={part} detail={detail} />
    </section>
  )
}

function PartBody({ part, detail }: { part: Part; detail: ItemDetail }) {
  const t = useT()
  const plugins = useLatest('plugins.list', {}, { scopes: ['plugins'] }).data?.items ?? []
  switch (part) {
    case 'merged':
      return detail.merged_from.map((m) => (
        <ListRow key={m.ref} title={m.title} subtitle={m.ref} meta={<Status tone={m.state === 'done' ? 'done' : 'warn'} pulse={m.state !== 'done'} label={t(m.state === 'done' ? 'chat.merged_done' : 'chat.merged_summarizing')} />} interactive={false} />
      ))
    case 'watch': {
      const w = detail.watch!
      return (
        <KeyValue
          rows={[
            { k: t('chat.watch_state'), v: <Status tone={w.state === 'wait' ? 'ink' : 'idle'} label={WATCH_STATES[w.state] ? t(WATCH_STATES[w.state]!) : w.state} /> },
            { k: t('chat.watch_schedule'), v: w.schedule },
            { k: t('chat.watch_last'), v: ago(w.last_checked) || '—' },
          ]}
        />
      )
    }
    case 'refs':
      return detail.refs.map((r) => (
        <ListRow key={r.url} title={r.title ?? r.url} subtitle={r.kind} onClick={() => void openUrl(r.url)} leading={<ExternalLink className="size-4 text-ink2" />} />
      ))
    case 'comments':
      return detail.comments.map((c) => <ListRow key={c.id} title={c.title ?? c.body ?? ''} subtitle={ago(c.created_at)} interactive={false} />)
    case 'activity':
      return <ActivityList items={detail.activity} pluginName={(id) => plugins.find((p) => p.id === id)?.name ?? id} />
  }
}

function EditDialog({ open, onOpenChange, detail, onSaved }: { open: boolean; onOpenChange: (o: boolean) => void; detail: ItemDetail; onSaved: () => void }) {
  const t = useT()
  const [title, setTitle] = React.useState(detail.item.title ?? '')
  const [body, setBody] = React.useState(detail.item.body ?? '')
  // 여는 때의 값. 쓰는 동안 뒤에서 정리가 끝나도 쓰던 글을 지우지 않고, 고친 칸만 보낸다
  const from = React.useRef({ title, body })
  React.useEffect(() => {
    if (!open) return
    from.current = { title: detail.item.title ?? '', body: detail.item.body ?? '' }
    setTitle(from.current.title)
    setBody(from.current.body)
  }, [open])
  const save = async () => {
    const patch = { ...(title !== from.current.title ? { title } : {}), ...(body !== from.current.body ? { body } : {}) }
    if (!Object.keys(patch).length || (await act('app.update', { ref: detail.item.ref, ...patch }))) {
      onOpenChange(false)
      onSaved()
    }
  }
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title={t('chat.edit_title')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={() => onOpenChange(false)}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!title.trim()} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('chat.field_title')} htmlFor="task-title">
            <Input id="task-title" value={title} onChange={(e) => setTitle(e.target.value)} />
          </Field>
          <Field label={t('chat.field_body')} htmlFor="task-body">
            <MarkdownArea id="task-body" label={t('chat.field_body')} value={body} onChange={setBody} onSubmit={() => title.trim() && void save()} className="min-h-40 max-h-96" />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}
