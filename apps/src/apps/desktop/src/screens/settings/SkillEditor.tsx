// 지침(스킬) 고치기 창: 섹션마다 글을 고쳐 ~/.tting/skills 사본에 저장하고, 원래대로 되돌린다.
import { AlertDialog, Badge, Button, Dialog, DialogContent, ErrorLine, Field, SkeletonList, Textarea, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { SkillDoc } from '../../api-types'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'

const ROWS_MIN = 4
const ROWS_MAX = 18

const rowsFor = (text: string) => Math.min(ROWS_MAX, Math.max(ROWS_MIN, text.split('\n').length + 1))

export function SkillEditor({ id, onClose }: { id: string; onClose: () => void }) {
  const t = useT()
  const q = useLatest('skills.get', { id }, { scopes: ['skills'] })
  const [draft, setDraft] = React.useState<Record<string, string>>({})
  const [busy, setBusy] = React.useState(false)
  const [confirmReset, setConfirmReset] = React.useState(false)
  const doc = q.data
  const changed = doc ? doc.sections.filter((s) => draft[s.key] !== undefined && draft[s.key] !== s.text) : []

  const done = (r: SkillDoc | undefined, msg: string) => {
    if (!r) return
    q.set(r)
    setDraft({})
    toast(msg, { level: 'ok' })
  }
  const save = async () => {
    setBusy(true)
    const r = await act('skills.save', { id, sections: Object.fromEntries(changed.map((s) => [s.key, draft[s.key]!])) })
    setBusy(false)
    done(r, t('work.skill_saved'))
  }
  const reset = async () => {
    setBusy(true)
    const r = await act('skills.reset', { id })
    setBusy(false)
    done(r, t('work.skill_reset_done'))
  }

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="lg"
        title={
          <span className="flex items-center gap-2">
            <span className="truncate">{doc?.title || id}</span>
            {doc?.custom ? (<Badge tone="accent">{t('work.skill_custom')}</Badge>) : doc?.edited ? (<Badge tone="accent">{t('work.skill_edited')}</Badge>) : null}
          </span>
        }
        description={doc ? [doc.description, t('work.skill_saved_at', { id })].filter(Boolean).join(' · ') : undefined}
        closeLabel={t('common.close')}
        footer={
          <>
            {doc && !doc.custom && doc.edited ? (
              <Button variant="ghost" className="mr-auto" disabled={busy} onClick={() => setConfirmReset(true)}>
                {t('work.skill_reset')}
              </Button>
            ) : null}
            {changed.length ? <span className="self-center text-meta text-ink2">{t('work.skill_changed')}</span> : null}
            <Button onClick={onClose}>{t('common.close')}</Button>
            <Button variant="primary" disabled={busy || !changed.length} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        {q.error && !doc ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
        ) : !doc ? (
          <SkeletonList />
        ) : (
          <div className="flex flex-col gap-4">
            {doc.sections.map((s) => {
              const value = draft[s.key] ?? s.text
              return (
                <Field
                  key={s.key}
                  label={<span className="font-mono">## {s.key}</span>}
                  htmlFor={`skill-${s.key}`}
                  hint={doc.custom ? undefined : s.slots.length ? t('work.skill_slots', { slots: s.slots.map((x) => `{{${x}}}`).join(' ') }) : t('work.skill_no_slots')}
                >
                  <Textarea
                    id={`skill-${s.key}`}
                    rows={rowsFor(value)}
                    className="text-sub"
                    value={value}
                    onChange={(e) => setDraft((d) => ({ ...d, [s.key]: e.target.value }))}
                  />
                </Field>
              )
            })}
          </div>
        )}
      </DialogContent>
      <AlertDialog
        open={confirmReset}
        onOpenChange={setConfirmReset}
        title={t('work.skill_reset_title')}
        description={t('work.skill_reset_body')}
        confirmLabel={t('work.skill_reset')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void reset()}
      />
    </Dialog>
  )
}
