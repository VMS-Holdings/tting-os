// 배치 작업 → 예약 프롬프트 작업: 목록 · 편집 창 · 기록 창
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
import type { BatchJob, BatchJobRun, Effort, JobRunState } from '../../api-types'
import { ago, hhmm, shortDate, t, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { act, useLatest } from '../../shell/data'
import { draftOf, nextLabel, RecurField, recurLabel, recurOf } from '../trigger/recur'

const DEFAULT = '__default'
const EFFORTS: Exclude<Effort, ''>[] = ['low', 'medium', 'high', 'xhigh', 'max']
const HISTORY_LIMIT = 30

const STATE_TONE: Record<JobRunState, Tone> = { running: 'accent', done: 'ok', failed: 'danger', skipped: 'idle' }

const when = (iso: string) => `${shortDate(iso)} ${hhmm(iso)}`

function lastLine(r: BatchJobRun | null): string {
  if (!r) return t('batch.job_never')
  return `${t(`batch.state_${r.state}`)} ${ago(r.finished_at ?? r.started_at)}`
}

export function JobsCard({ active }: { active: boolean }) {
  const t = useT()
  const q = useLatest('jobs.list', {}, { active, scopes: ['jobs'] })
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
          <ErrorLine onRetry={q.reload}>{q.error}</ErrorLine>
        ) : !q.data ? (
          <SkeletonList />
        ) : !q.data.items.length ? (
          <EmptyState icon={<Clock />} title={t('batch.job_empty')} compact />
        ) : (
          q.data.items.map((j) => <JobRow key={j.id} j={j} reload={q.reload} onEdit={() => setEditing(j)} onHistory={() => setHistory(j)} />)
        )}
      </CardBody>
      {editing ? <JobDialog initial={editing} active={active} onClose={() => setEditing(null)} onSaved={q.reload} /> : null}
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

function JobDialog({ initial, active, onClose, onSaved }: { initial: Partial<BatchJob>; active: boolean; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {}, { active })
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
          <ErrorLine onRetry={q.reload}>{q.error}</ErrorLine>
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
