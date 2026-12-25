// 여러 할 일에 한 번에 Run 을 맡긴다: 거른 할 일을 미리 보고 같은 명세로 시작한다.
import { Badge, Button, Dialog, DialogContent, ErrorLine, Field, Input, ListRow, Select, SkeletonList, Textarea, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { StartManyResult } from '../../api-types'
import { useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { joinModel, splitModel } from '../../parts/models'
import { firstRole, roleOptions, useRoles } from '../../parts/roles'
import { StatusIcon, statusLabel } from '../../parts/task'
import { refLabel } from '../../parts/task-source'
import { act, useLatest } from '../../shell/data'

const BULK_STATUSES = ['open', 'backlog', 'todo', 'in_progress', 'in_review'] as const
const BULK_LIMIT = 20
const PREVIEW_ROWS = 6

export function BulkDialog({ onClose }: { onClose: () => void }) {
  const t = useT()
  const roles = useRoles(true)
  const agents = useLatest('agents.overview', {})
  const [status, setStatus] = React.useState<string>('open')
  const [topic, setTopic] = React.useState('')
  const [q, setQ] = React.useState('')
  const [note, setNote] = React.useState('')
  const [chosen, setRole] = React.useState<string>()
  const role = chosen ?? firstRole(roles)
  const [model, setModel] = React.useState(() => splitModel(''))
  const own = roles.find((r) => r.name === role)
  const run = agents.data?.areas.run
  const [busy, setBusy] = React.useState(false)
  const [result, setResult] = React.useState<StartManyResult | null>(null)
  const filter = { status, ...(topic.trim() ? { topic: topic.trim() } : {}), ...(q.trim() ? { q: q.trim() } : {}) }
  const preview = useLatest('app.tasks', { ...filter, limit: BULK_LIMIT })
  const tasks = (preview.data?.items ?? []).filter((i) => i.kind === 'task')
  const start = async () => {
    setBusy(true)
    const r = await act('runs.start_many', { ...filter, note: note.trim(), role, ...(model.model ? { model: joinModel(model) } : {}), limit: BULK_LIMIT })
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
                <ListRow key={s.ref} interactive={false} className="px-0" title={tasks.find((i) => i.ref === s.ref)?.title ?? s.ref} subtitle={s.reason} />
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
                <ErrorLine onRetry={preview.reload} retryLabel={t('common.retry')}>
                  {preview.error}
                </ErrorLine>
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
                      leading={refLabel(i.ref) ? <span className="w-16 font-mono text-meta text-ink2">{i.ref}</span> : <StatusIcon status={i.status} />}
                      title={<span className="truncate">{i.title}</span>}
                      meta={<Badge tone="outline">{statusLabel(i.status)}</Badge>}
                    />
                  ))}
                  {tasks.length > PREVIEW_ROWS ? <p className="pt-1 text-meta text-ink2">{t('batch.bulk_more', { n: tasks.length - PREVIEW_ROWS })}</p> : null}
                </div>
              )}
            </div>
            <Field label={t('batch.bulk_note')} hint={t('batch.bulk_note_hint')} htmlFor="bulk-note">
              <Textarea id="bulk-note" rows={4} value={note} onChange={(e) => setNote(e.target.value)} placeholder={t('chat.spec_placeholder')} />
            </Field>
            <div className="grid grid-cols-3 gap-3">
              <Field label={t('chat.role')}>
                <Select aria-label={t('chat.role')} value={role} onValueChange={setRole} options={roleOptions(roles)} />
              </Field>
              <ModelEffortPicker
                layout="fields"
                pins
                size="md"
                value={model}
                onChange={setModel}
                catalog={agents.data}
                standing={own?.effort || run?.effort}
                follow={{ label: t('trigger.model_default'), model: own?.model || run?.model || '' }}
              />
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
