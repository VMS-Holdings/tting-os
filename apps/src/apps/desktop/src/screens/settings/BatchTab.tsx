// 설정 → 배치 작업: 예약 프롬프트 작업 · 예약 Run · 여러 할 일에 Run 시작 · 시스템 배치 주기
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  Dialog,
  DialogContent,
  ErrorLine,
  Field,
  Input,
  ListRow,
  ModelPicker,
  Select,
  SkeletonList,
  Switch,
  Textarea,
  toast,
} from '@tting-os/ui'
import { Plus } from 'lucide-react'
import * as React from 'react'
import type { LoopSetting, Schedule, StartManyResult } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { roleOptions, useRoles } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { ScheduleDialog, ScheduleList, useSchedules } from '../trigger/schedules'
import { JobsCard } from './JobsCard'

const BULK_STATUSES = ['open', 'backlog', 'todo', 'in_progress', 'in_review'] as const
const BULK_LIMIT = 20
const PREVIEW_ROWS = 6
const KNOWN_LOOPS = ['collect', 'enrich', 'knowledge', 'knowledge_layers', 'watch', 'db_backup']

export function BatchTab({ active }: { active: boolean }) {
  return (
    <div className="flex flex-col gap-4">
      <JobsCard active={active} />
      <SchedulesCard active={active} />
      <BulkCard active={active} />
      <LoopsCard active={active} />
    </div>
  )
}

function SchedulesCard({ active }: { active: boolean }) {
  const t = useT()
  const q = useSchedules(active)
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
        <ScheduleList q={q} active={active} onEdit={setEditing} />
      </CardBody>
      {editing ? <ScheduleDialog initial={editing} active={active} onClose={() => setEditing(null)} onSaved={q.reload} /> : null}
    </Card>
  )
}

function BulkCard({ active }: { active: boolean }) {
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
      {open ? <BulkDialog active={active} onClose={() => setOpen(false)} /> : null}
    </Card>
  )
}

function BulkDialog({ active, onClose }: { active: boolean; onClose: () => void }) {
  const t = useT()
  const roles = useRoles(active)
  const agents = useLatest('agents.overview', {}, { active })
  const [status, setStatus] = React.useState<string>('open')
  const [topic, setTopic] = React.useState('')
  const [q, setQ] = React.useState('')
  const [note, setNote] = React.useState('')
  const [role, setRole] = React.useState('developer')
  const [model, setModel] = React.useState<string>()
  const [busy, setBusy] = React.useState(false)
  const [result, setResult] = React.useState<StartManyResult | null>(null)
  const filter = { status, ...(topic.trim() ? { topic: topic.trim() } : {}), ...(q.trim() ? { q: q.trim() } : {}) }
  const preview = useLatest('app.tasks', { ...filter, limit: BULK_LIMIT }, { active })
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
                  options={BULK_STATUSES.map((s) => ({ value: s, label: t(`batch.status_${s}`) }))}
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
                <ErrorLine onRetry={preview.reload}>{preview.error}</ErrorLine>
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

function LoopsCard({ active }: { active: boolean }) {
  const t = useT()
  const q = useLatest('settings.loops', {}, { active, scopes: ['settings'] })
  return (
    <Card data-section="loops">
      <CardHeader title={t('batch.loops')} description={t('batch.loops_hint')} />
      <CardBody className="flex flex-col divide-y divide-line">
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload}>{q.error}</ErrorLine>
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
              <Button variant="link" size="sm" onClick={() => go({ screen: 'settings', tab: 'agent' })}>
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
