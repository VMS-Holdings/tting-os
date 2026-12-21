// 할 일 작업대 왼쪽 위: 제목 · 지금 표시, 붙은 정보(TaskMeta 와 같은 차례, 여기서는 고칠 수 있다), 끝낼지 묻는 배너, 늘 보이는 동작 줄
import {
  AlertDialog,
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
  Markdown,
  MarkdownArea,
  Menu,
  MenuContent,
  MenuItem,
  MenuLabel,
  MenuTrigger,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Skeleton,
  Status,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  cn,
} from '@tting-task-manager/ui'
import { ArrowRightLeft, ExternalLink, FileStack, Info, Mail, NotebookPen, Pencil, RefreshCw, Sparkles, Trash2 } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import { type ItemDetail, type LiveKind, TASK_STATUSES, type TaskOrigin, type TaskStatus } from '../../api-types'
import { ago, type MsgKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { pushUndoRef } from '../../shell/undo'
import { ActivityList } from '../../parts/activity'
import { FilesButton } from '../../parts/files'
import { shownStatus } from '../../parts/shown-status'
import { assigneeOf } from '../../parts/people'
import { LiveBadge, moveTask, PriorityName, statusLabel, StatusIcon, StatusName, TaskRef, TidyBadge, tidyAgain, tidyOf, updateTask } from '../../parts/task'
import { AssigneeField, DueField, type FieldPatch, ProjectField } from '../../parts/task-fields'
import { isLocalSource, projectOf, sourceName, topicOf } from '../../parts/task-source'
import { WorkPlaceLine } from '../../parts/work-place'

const WATCH_STATES: Record<string, MsgKey> = { wait: 'trigger.state_wait', pause: 'trigger.state_pause', done: 'trigger.state_done' }

export function TaskHead({
  detail,
  live,
  waits = false,
  error,
  reload,
  compact,
  outputs,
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
}) {
  const t = useT()
  const [editing, setEditing] = React.useState(false)
  const [confirmDelete, setConfirmDelete] = React.useState(false)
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
  const finishAsk = !!item.meta.finish_ask && item.status !== 'done'

  const shown = shownStatus(item.status, waits)
  const move = (status: TaskStatus) => void moveTask(item, status, waits).then(reload)
  const save = (patch: FieldPatch) => void updateTask(item, patch).then(reload)

  return (
    <div data-task-head className="flex h-full min-h-0 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto px-4 pt-3 pb-1">
        <div className="flex items-start gap-2">
          <h1 className={cn('min-w-0 flex-1 font-semibold text-ink', compact ? 'line-clamp-2 text-sub' : 'text-body')}>{item.title}</h1>
          <TidyBadge item={item} />
          <LiveBadge kind={live} />
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-meta text-ink2">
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
        {item.body && !compact ? <p className="mt-1.5 line-clamp-2 text-meta text-ink2">{item.body.replace(/[*`]/g, '').replace(/^\s*[#>-]+\s*/gm, '').replace(/\s+/g, ' ').trim()}</p> : null}
      </div>
      {finishAsk ? (
        <div className="shrink-0 px-4 py-1">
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
      <div data-task-actions className="flex shrink-0 flex-wrap items-center gap-1 px-3 pt-1 pb-2">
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
        <Details detail={detail} />
        {outputs ? (
          <Button size="sm" variant="ghost" onClick={outputs.open} data-testid="task-outputs">
            <FileStack />
            {t('chat.outputs_n', { n: outputs.n })}
          </Button>
        ) : null}
        <FilesButton task={ref} />
        <span className="flex-1" />
        <IconButton label={t('common.delete')} size="sm" onClick={() => setConfirmDelete(true)}>
          <Trash2 />
        </IconButton>
      </div>
      <EditDialog open={editing} onOpenChange={setEditing} detail={detail} onSaved={reload} />
      <AlertDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={t('chat.delete_title')}
        description={item.title ?? ''}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() =>
          void act('app.delete', { ref }).then((r) => {
            if (!r) return
            go({ screen: 'rooms' })
            pushUndoRef(t('common.deleted'), ref)
          })
        }
      />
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

function Details({ detail }: { detail: ItemDetail }) {
  const t = useT()
  const { item } = detail
  const plugins = useLatest('plugins.list', {}, { scopes: ['plugins'] }).data?.items ?? []
  const pluginName = (id: string) => plugins.find((p) => p.id === id)?.name ?? id
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost">
          <Info />
          {t('chat.details')}
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-popover p-0">
        <Tabs defaultValue="desc">
          <TabsList className="px-3">
            <TabsTrigger value="desc">{t('chat.tab_description')}</TabsTrigger>
            <TabsTrigger value="merged" count={detail.merged_from.length}>
              {t('chat.tab_merged')}
            </TabsTrigger>
            <TabsTrigger value="watch">{t('chat.tab_watch')}</TabsTrigger>
            <TabsTrigger value="refs" count={detail.refs.length}>
              {t('chat.tab_refs')}
            </TabsTrigger>
            <TabsTrigger value="comments" count={detail.comments.length}>
              {t('chat.tab_comments')}
            </TabsTrigger>
            <TabsTrigger value="activity" count={detail.activity.length}>
              {t('chat.tab_activity')}
            </TabsTrigger>
          </TabsList>
          <div className="max-h-scroll overflow-y-auto p-3">
            <TabsContent value="desc">
              {item.body ? <Markdown compact htmlAsText>{item.body}</Markdown> : <Empty />}
            </TabsContent>
            <TabsContent value="merged">
              {detail.merged_from.length ? (
                detail.merged_from.map((m) => (
                  <ListRow key={m.ref} title={m.title} subtitle={m.ref} meta={<Status tone={m.state === 'done' ? 'done' : 'warn'} pulse={m.state !== 'done'} label={t(m.state === 'done' ? 'chat.merged_done' : 'chat.merged_summarizing')} />} interactive={false} />
                ))
              ) : (
                <Empty />
              )}
            </TabsContent>
            <TabsContent value="watch">
              {detail.watch ? (
                <KeyValue
                  rows={[
                    { k: t('chat.watch_state'), v: <Status tone={detail.watch.state === 'wait' ? 'ink' : 'idle'} label={WATCH_STATES[detail.watch.state] ? t(WATCH_STATES[detail.watch.state]!) : detail.watch.state} /> },
                    { k: t('chat.watch_schedule'), v: detail.watch.schedule },
                    { k: t('chat.watch_last'), v: ago(detail.watch.last_checked) || '—' },
                  ]}
                />
              ) : (
                <Empty />
              )}
            </TabsContent>
            <TabsContent value="refs">
              {detail.refs.length ? (
                detail.refs.map((r) => (
                  <ListRow key={r.url} title={r.title ?? r.url} subtitle={r.kind} onClick={() => void openUrl(r.url)} leading={<ExternalLink className="size-4 text-ink2" />} />
                ))
              ) : (
                <Empty />
              )}
            </TabsContent>
            <TabsContent value="comments">
              {detail.comments.length ? (
                detail.comments.map((c) => <ListRow key={c.id} title={c.title ?? c.body ?? ''} subtitle={ago(c.created_at)} interactive={false} />)
              ) : (
                <Empty />
              )}
            </TabsContent>
            <TabsContent value="activity">{detail.activity.length ? <ActivityList items={detail.activity} pluginName={pluginName} /> : <Empty />}</TabsContent>
          </div>
        </Tabs>
      </PopoverContent>
    </Popover>
  )
}

function Empty() {
  const t = useT()
  return <div className="py-4 text-center text-meta text-ink2">{t('common.empty')}</div>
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
