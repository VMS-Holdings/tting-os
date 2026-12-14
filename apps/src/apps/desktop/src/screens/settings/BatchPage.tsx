// 설정 → 배치 작업: 예약 프롬프트 작업 · 예약 Run · 여러 할 일에 Run 시작 · 시스템 배치 주기
import {
  AlertDialog,
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  Dialog,
  DialogContent,
  Dot,
  EmptyState,
  ErrorLine,
  Field,
  IconButton,
  Input,
  ListRow,
  Markdown,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  ModelPicker,
  Segmented,
  Select,
  SkeletonList,
  Switch,
  Textarea,
  toast,
  type Tone,
} from '@tting-os/ui'
import { Clock, MoreHorizontal, Plus } from 'lucide-react'
import * as React from 'react'
import type { BatchJob, BatchJobRun, Effort, JobRunState, LoopSetting, Schedule, StartManyResult } from '../../api-types'
import { ago, hhmm, type MsgKey, shortDate, t, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { roleOptions, useRoles } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { draftOf, nextLabel, RecurField, recurLabel, recurOf } from '../trigger/recur'
import { ScheduleDialog, ScheduleList, useSchedules } from '../trigger/schedules'
import { SettingsPage } from './parts'

const BULK_STATUSES = ['open', 'backlog', 'todo', 'in_progress', 'in_review'] as const
const BULK_LIMIT = 20
const PREVIEW_ROWS = 6
const KNOWN_LOOPS = ['collect', 'enrich', 'knowledge', 'knowledge_layers', 'watch', 'db_backup']
const DEFAULT = '__default'
const EFFORTS: Exclude<Effort, ''>[] = ['low', 'medium', 'high', 'xhigh', 'max']
const HISTORY_LIMIT = 30

const STATE_TONE: Record<JobRunState, Tone> = { running: 'accent', done: 'ok', failed: 'danger', skipped: 'idle' }

const when = (iso: string) => `${shortDate(iso)} ${hhmm(iso)}`

export function BatchPage() {
  const t = useT()
  return (
    <SettingsPage title={t('settings.menu.batch')} description={t('settings.menu_desc.batch')}>
      <div className="flex flex-col gap-4">
        <JobsCard />
        <SchedulesCard />
        <BulkCard />
        <LoopsCard />
      </div>
    </SettingsPage>
  )
}

function SchedulesCard() {
  const t = useT()
  const q = useSchedules(true)
  const [editing, setEditing] = React.useState<Partial<Schedule> | null>(null)
  return (
    <Card data-section="schedules">
      <CardHeader
        title={t('batch.schedules')}
        description={t('batch.schedules_hint')}
        actions={
          <Button size="sm" onClick={() => setEditing({})}>
            <Plus />
            {t('trigger.new_schedule')}
          </Button>
        }
      />
      <CardBody>
        <ScheduleList q={q} active onEdit={setEditing} />
      </CardBody>
      {editing ? <ScheduleDialog initial={editing} active onClose={() => setEditing(null)} onSaved={q.reload} /> : null}
    </Card>
  )
}

function BulkCard() {
  const t = useT()
  const [open, setOpen] = React.useState(false)
  return (
    <Card data-section="bulk">
      <CardHeader
        title={t('batch.bulk')}
        description={t('batch.bulk_hint')}
        actions={
          <Button size="sm" onClick={() => setOpen(true)}>
            {t('batch.bulk_open')}
          </Button>
        }
      />
      {open ? <BulkDialog onClose={() => setOpen(false)} /> : null}
    </Card>
  )
}

function BulkDialog({ onClose }: { onClose: () => void }) {
  const t = useT()
  const roles = useRoles(true)
  const agents = useLatest('agents.overview', {})
  const [status, setStatus] = React.useState<string>('open')
  const [topic, setTopic] = React.useState('')
  const [q, setQ] = React.useState('')
  const [note, setNote] = React.useState('')
  const [role, setRole] = React.useState('developer')
  const [model, setModel] = React.useState<string>()
  const [busy, setBusy] = React.useState(false)
  const [result, setResult] = React.useState<StartManyResult | null>(null)
  const filter = { status, ...(topic.trim() ? { topic: topic.trim() } : {}), ...(q.trim() ? { q: q.trim() } : {}) }
  const preview = useLatest('app.tasks', { ...filter, limit: BULK_LIMIT })
  const tasks = (preview.data?.items ?? []).filter((i) => i.kind === 'task')
  const start = async () => {
    setBusy(true)
    const r = await act('runs.start_many', { ...filter, note: note.trim(), role, ...(model ? { model } : {}), limit: BULK_LIMIT })
    setBusy(false)
    if (!r) return
    toast(t('batch.bulk_done', { started: r.started.length, skipped: r.skipped.length }), { level: r.started.length ? 'ok' : 'info' })
    if (r.skipped.length) setResult(r)
    else onClose()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="lg"
        title={t('batch.bulk')}
        description={t('batch.bulk_hint')}
        closeLabel={t('common.close')}
        footer={
          result ? (
            <Button variant="primary" onClick={onClose}>
              {t('common.close')}
            </Button>
          ) : (
            <>
              <Button onClick={onClose}>{t('common.cancel')}</Button>
              <Button variant="primary" disabled={busy || !note.trim() || !tasks.length} onClick={() => void start()}>
                {t('batch.bulk_start', { n: tasks.length })}
              </Button>
            </>
          )
        }
      >
        {result ? (
          <div className="flex flex-col gap-2">
            <p className="text-sub text-ink">{t('batch.bulk_done', { started: result.started.length, skipped: result.skipped.length })}</p>
            <div className="text-meta font-semibold text-ink2">{t('batch.bulk_skipped')}</div>
            <div className="flex flex-col">
              {result.skipped.map((s) => (
                <ListRow key={s.ref} interactive={false} className="px-0" title={<span className="font-mono">{s.ref}</span>} subtitle={s.reason} />
              ))}
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-3 gap-3">
              <Field label={t('batch.bulk_status')}>
                <Select
                  aria-label={t('batch.bulk_status')}
                  value={status}
                  onValueChange={setStatus}
                  options={BULK_STATUSES.map((s) => ({ value: s, label: s === 'open' ? t('batch.status_open') : t(`common.status_${s}`) }))}
                />
              </Field>
              <Field label={t('batch.bulk_topic')} htmlFor="bulk-topic">
                <Input id="bulk-topic" value={topic} onChange={(e) => setTopic(e.target.value)} />
              </Field>
              <Field label={t('batch.bulk_q')} htmlFor="bulk-q">
                <Input id="bulk-q" value={q} onChange={(e) => setQ(e.target.value)} />
              </Field>
            </div>
            <div className="rounded-md border border-line px-3 py-2">
              {preview.error ? (
                <ErrorLine onRetry={preview.reload} retryLabel={t('common.retry')}>{preview.error}</ErrorLine>
              ) : !preview.data ? (
                <SkeletonList />
              ) : !tasks.length ? (
                <p className="py-1 text-meta text-ink2">{t('batch.bulk_none')}</p>
              ) : (
                <div className="flex flex-col">
                  <div className="flex items-center justify-between pb-1 text-meta text-ink2">
                    <span className="font-semibold">{t('batch.bulk_match', { n: tasks.length })}</span>
                    <span>{t('batch.bulk_limit', { n: BULK_LIMIT })}</span>
                  </div>
                  {tasks.slice(0, PREVIEW_ROWS).map((i) => (
                    <ListRow
                      key={i.id}
                      interactive={false}
                      className="min-h-8 px-0 py-1"
                      leading={<span className="w-16 font-mono text-meta text-ink2">{i.ref}</span>}
                      title={<span className="truncate">{i.title}</span>}
                      meta={<Badge tone="outline">{i.status}</Badge>}
                    />
                  ))}
                  {tasks.length > PREVIEW_ROWS ? <p className="pt-1 text-meta text-ink2">{t('batch.bulk_more', { n: tasks.length - PREVIEW_ROWS })}</p> : null}
                </div>
              )}
            </div>
            <Field label={t('batch.bulk_note')} hint={t('batch.bulk_note_hint')} htmlFor="bulk-note">
              <Textarea id="bulk-note" rows={4} value={note} onChange={(e) => setNote(e.target.value)} placeholder={t('chat.spec_placeholder')} />
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label={t('chat.role')}>
                <Select aria-label={t('chat.role')} value={role} onValueChange={setRole} options={roleOptions(roles)} />
              </Field>
              <Field label={t('common.model')}>
                <ModelPicker
                  size="md"
                  className="w-full"
                  value={model}
                  onChange={setModel}
                  models={modelOptions(withCurrent(agents.data?.chat_models ?? [], model))}
                  labels={pickerLabels(t('trigger.model_default'))}
                  aria-label={t('common.model')}
                />
              </Field>
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}

function LoopsCard() {
  const t = useT()
  const q = useLatest('settings.loops', {}, { scopes: ['settings'] })
  return (
    <Card data-section="loops">
      <CardHeader title={t('batch.loops')} description={t('batch.loops_hint')} />
      <CardBody className="flex flex-col divide-y divide-line">
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
        ) : !q.data ? (
          <SkeletonList />
        ) : (
          q.data.items.map((l) => <LoopRow key={l.name} l={l} onSaved={(items) => q.set({ items })} />)
        )}
      </CardBody>
    </Card>
  )
}

function LoopRow({ l, onSaved }: { l: LoopSetting; onSaved: (items: LoopSetting[]) => void }) {
  const t = useT()
  const known = KNOWN_LOOPS.includes(l.name)
  const name = known ? t(`batch.loop_${l.name}` as MsgKey) : l.name
  const [minutes, setMinutes] = React.useState(String(l.every_minutes))
  React.useEffect(() => setMinutes(String(l.every_minutes)), [l.every_minutes])
  const save = async (p: { every_minutes?: number; enabled?: boolean; weekdays_only?: boolean }) => {
    const r = await act('settings.set_loop', { name: l.name, ...p })
    if (r) {
      onSaved(r.items)
      toast(t('batch.loop_saved', { name }), { level: 'ok' })
    }
  }
  const commit = () => {
    const n = Math.round(Number(minutes))
    if (!Number.isFinite(n) || minutes.trim() === '') return setMinutes(String(l.every_minutes))
    const clamped = Math.min(l.max_minutes, Math.max(l.min_minutes, n))
    setMinutes(String(clamped))
    if (clamped !== l.every_minutes) void save({ every_minutes: clamped })
  }
  return (
    <div className="flex items-start gap-4 py-3" data-loop={l.name}>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-sub font-medium text-ink">{name}</span>
          <Badge tone="outline">{t(`batch.server_${l.server}`)}</Badge>
        </div>
        {known ? <p className="mt-0.5 text-meta text-ink2">{t(`batch.loop_desc_${l.name}` as MsgKey)}</p> : null}
        <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-2">
          <label className="flex items-center gap-2 text-meta text-ink2">
            {t('batch.every_minutes')}
            <Input
              type="number"
              inputMode="numeric"
              size="sm"
              className="w-20"
              min={l.min_minutes}
              max={l.max_minutes}
              value={minutes}
              disabled={!l.enabled}
              onChange={(e) => setMinutes(e.target.value)}
              onBlur={commit}
              onKeyDown={(e) => e.key === 'Enter' && commit()}
            />
            <span>{t('batch.minutes_range', { min: l.min_minutes, max: l.max_minutes, def: l.default_minutes })}</span>
          </label>
          {l.weekdays_only !== null ? (
            <label className="flex items-center gap-2 text-meta text-ink2">
              <Switch checked={l.weekdays_only} disabled={!l.enabled} onCheckedChange={(on) => void save({ weekdays_only: on })} aria-label={t('batch.weekdays_only')} />
              {t('batch.weekdays_only')}
            </label>
          ) : null}
          {l.model_role ? (
            <span className="flex items-center gap-1 text-meta text-ink2">
              {t(`batch.model_role_${l.model_role}`)}
              <Button variant="link" size="sm" onClick={() => go({ screen: 'settings', tab: 'models' })}>
                {t('batch.change_model')}
              </Button>
            </span>
          ) : null}
        </div>
      </div>
      <Switch checked={l.enabled} onCheckedChange={(on) => void save({ enabled: on })} aria-label={t('batch.loop_enabled')} />
    </div>
  )
}

function lastLine(r: BatchJobRun | null): string {
  if (!r) return t('batch.job_never')
  return `${t(`batch.state_${r.state}`)} ${ago(r.finished_at ?? r.started_at)}`
}

function JobsCard() {
  const t = useT()
  const q = useLatest('jobs.list', {}, { scopes: ['jobs'] })
  const [editing, setEditing] = React.useState<Partial<BatchJob> | null>(null)
  const [history, setHistory] = React.useState<BatchJob | null>(null)
  return (
    <Card data-section="jobs">
      <CardHeader
        title={t('batch.jobs')}
        description={t('batch.jobs_hint')}
        actions={
          <Button size="sm" onClick={() => setEditing({})}>
            <Plus />
            {t('batch.job_add')}
          </Button>
        }
      />
      <CardBody className="flex flex-col divide-y divide-line">
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
        ) : !q.data ? (
          <SkeletonList />
        ) : !q.data.items.length ? (
          <EmptyState icon={<Clock />} title={t('batch.job_empty')} compact />
        ) : (
          q.data.items.map((j) => <JobRow key={j.id} j={j} reload={q.reload} onEdit={() => setEditing(j)} onHistory={() => setHistory(j)} />)
        )}
      </CardBody>
      {editing ? <JobDialog initial={editing} onClose={() => setEditing(null)} onSaved={q.reload} /> : null}
      {history ? <HistoryDialog job={history} onClose={() => setHistory(null)} /> : null}
    </Card>
  )
}

function JobRow({ j, reload, onEdit, onHistory }: { j: BatchJob; reload: () => void; onEdit: () => void; onHistory: () => void }) {
  const t = useT()
  const [del, setDel] = React.useState(false)
  const save = (enabled: boolean) =>
    act('jobs.save', {
      id: j.id,
      title: j.title,
      prompt: j.prompt,
      recur: j.recur,
      ...(j.model ? { model: j.model } : {}),
      ...(j.effort ? { effort: j.effort } : {}),
      tools: j.tools,
      notify: j.notify,
      enabled,
    }).then((r) => r && reload())
  const runNow = async () => {
    if (await act('jobs.run_now', { id: j.id })) {
      toast(t('batch.job_started', { title: j.title }), { level: 'ok' })
      reload()
    }
  }
  const next = j.enabled ? nextLabel(j.next_at) : null
  return (
    <>
      <ListRow
        className="px-0"
        onClick={onHistory}
        leading={<Dot tone={j.last ? STATE_TONE[j.last.state] : 'idle'} pulse={j.last?.state === 'running'} />}
        title={<span className="truncate font-medium">{j.title}</span>}
        subtitle={[recurLabel(j.recur), j.model ? modelLabel(j.model) : t('batch.job_model_default'), lastLine(j.last), next].filter(Boolean).join(' · ')}
        actions={
          <span className="flex items-center gap-1" onClick={(e) => e.stopPropagation()}>
            <Switch checked={j.enabled} onCheckedChange={(on) => void save(on)} aria-label={t('batch.job_enabled')} />
            <Menu>
              <MenuTrigger asChild>
                <IconButton label={t('common.menu')} noTooltip>
                  <MoreHorizontal />
                </IconButton>
              </MenuTrigger>
              <MenuContent>
                <MenuItem disabled={j.last?.state === 'running'} onSelect={() => void runNow()}>
                  {t('batch.job_run_now')}
                </MenuItem>
                <MenuItem onSelect={onHistory}>{t('batch.job_history')}</MenuItem>
                <MenuItem onSelect={onEdit}>{t('common.edit')}</MenuItem>
                <MenuSeparator />
                <MenuItem danger onSelect={() => setDel(true)}>
                  {t('batch.job_delete')}
                </MenuItem>
              </MenuContent>
            </Menu>
          </span>
        }
      />
      <AlertDialog
        open={del}
        onOpenChange={setDel}
        title={t('batch.job_delete')}
        description={t('batch.job_delete_body', { title: j.title })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void act('jobs.delete', { id: j.id }).then((r) => r !== undefined && reload())}
      />
    </>
  )
}

function JobDialog({ initial, onClose, onSaved }: { initial: Partial<BatchJob>; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {})
  const [title, setTitle] = React.useState(initial.title ?? '')
  const [prompt, setPrompt] = React.useState(initial.prompt ?? '')
  const [draft, setDraft] = React.useState(() => draftOf(initial.recur))
  const [model, setModel] = React.useState(initial.model ?? '')
  const [effort, setEffort] = React.useState<Effort>(initial.effort ?? '')
  const [tools, setTools] = React.useState<BatchJob['tools']>(initial.tools ?? 'read')
  const [notify, setNotify] = React.useState(initial.notify ?? true)
  const [enabled, setEnabled] = React.useState(initial.enabled ?? true)
  const [busy, setBusy] = React.useState(false)
  const recur = recurOf(draft)
  const valid = !!title.trim() && !!prompt.trim() && recur !== null
  const save = async () => {
    if (!valid || !recur) return
    setBusy(true)
    const r = await act('jobs.save', {
      ...(initial.id ? { id: initial.id } : {}),
      title: title.trim(),
      prompt: prompt.trim(),
      recur,
      ...(model ? { model } : {}),
      ...(effort ? { effort } : {}),
      tools,
      notify,
      enabled,
    })
    setBusy(false)
    if (r) {
      onSaved()
      onClose()
    }
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="lg"
        title={initial.id ? t('batch.job_edit') : t('batch.job_new')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid || busy} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('batch.job_title')} htmlFor="job-title">
            <Input id="job-title" value={title} onChange={(e) => setTitle(e.target.value)} />
          </Field>
          <Field label={t('batch.job_prompt')} hint={t('batch.job_prompt_hint')} htmlFor="job-prompt">
            <Textarea id="job-prompt" rows={5} value={prompt} onChange={(e) => setPrompt(e.target.value)} placeholder={t('batch.job_prompt_placeholder')} />
          </Field>
          <RecurField value={draft} onChange={setDraft} idPrefix="job" />
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('common.model')}>
              <ModelPicker
                size="md"
                className="w-full"
                value={model || DEFAULT}
                onChange={(m) => setModel(m === DEFAULT ? '' : m)}
                models={modelOptions(withCurrent(agents.data?.chat_models ?? [], model || null))}
                special={[{ id: DEFAULT, label: t('batch.job_model_default') }]}
                labels={pickerLabels(t('common.model'))}
                aria-label={t('common.model')}
              />
            </Field>
            <Field label={t('work.effort')}>
              <Select
                aria-label={t('work.effort')}
                value={effort || DEFAULT}
                onValueChange={(v) => setEffort(EFFORTS.find((e) => e === v) ?? '')}
                options={[{ value: DEFAULT, label: t('work.effort_default') }, ...EFFORTS.map((e) => ({ value: e, label: t(`work.effort_${e}`) }))]}
              />
            </Field>
          </div>
          <Field label={t('batch.job_tools')} hint={t('batch.job_tools_hint')}>
            <Segmented<BatchJob['tools']>
              className="self-start"
              aria-label={t('batch.job_tools')}
              value={tools}
              onChange={setTools}
              options={[
                { value: 'read', label: t('batch.job_tools_read') },
                { value: 'none', label: t('batch.job_tools_none') },
              ]}
            />
          </Field>
          <div className="flex flex-col divide-y divide-line">
            <Field inline label={t('batch.job_notify')}>
              <Switch checked={notify} onCheckedChange={setNotify} aria-label={t('batch.job_notify')} />
            </Field>
            <Field inline label={t('batch.job_enabled')}>
              <Switch checked={enabled} onCheckedChange={setEnabled} aria-label={t('batch.job_enabled')} />
            </Field>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function HistoryDialog({ job, onClose }: { job: BatchJob; onClose: () => void }) {
  const t = useT()
  const q = useLatest('jobs.history', { id: job.id, limit: HISTORY_LIMIT }, { scopes: ['jobs'] })
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent width="lg" title={t('batch.job_history_title', { title: job.title })} description={recurLabel(job.recur)} closeLabel={t('common.close')}>
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
        ) : !q.data ? (
          <SkeletonList />
        ) : !q.data.items.length ? (
          <EmptyState icon={<Clock />} title={t('batch.job_history_empty')} compact />
        ) : (
          <div className="flex flex-col gap-4">
            {q.data.items.map((r) => (
              <div key={r.id} className="flex flex-col gap-2">
                <div className="flex flex-wrap items-center gap-2 text-meta text-ink2">
                  <Dot tone={STATE_TONE[r.state]} pulse={r.state === 'running'} />
                  <span className="font-medium text-ink">{t(`batch.state_${r.state}`)}</span>
                  <span>{when(r.started_at)}</span>
                  <Badge tone="outline">{t(`batch.origin_${r.origin}`)}</Badge>
                  {r.cost_usd !== null ? <span className="font-mono">{t('batch.job_cost', { cost: r.cost_usd.toFixed(3) })}</span> : null}
                </div>
                {r.error ? r.state === 'skipped' ? <p className="text-meta text-ink2">{r.error}</p> : <ErrorLine>{r.error}</ErrorLine> : null}
                {r.output ? (
                  <div className="rounded-md border border-line bg-panel px-3 py-2">
                    <Markdown compact>{r.output}</Markdown>
                  </div>
                ) : r.state === 'done' ? (
                  <p className="text-meta text-ink2">{t('batch.job_no_output')}</p>
                ) : null}
              </div>
            ))}
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
