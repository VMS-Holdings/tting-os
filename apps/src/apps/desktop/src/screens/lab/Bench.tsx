// 프롬프트 · 스킬 하나의 테스트: 후보(줄) × 모델(칸)을 네 번씩 돌려 목표에 가장 가까운 것을 찾고, 그 글로 바꾼다.
import { AlertDialog, Badge, Button, Dialog, DialogContent, EmptyState, ErrorLine, Field, IconButton, Input, Progress, ScrollArea, Section, SkeletonList, Textarea, cn, toast } from '@tting-task-manager/ui'
import { ArrowLeft, Pencil, Play, Plus, Square, X } from 'lucide-react'
import * as React from 'react'
import type { LabBench, LabCandidate, LabCase, LabCell } from '../../api-types'
import { ago, useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { joinModel, type ModelCatalog, modelChoices, modelLabel, splitModel, switchModel } from '../../parts/models'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { FRAME, ListBox } from '../skills/parts'
import { labRoute, useSubjectText } from './LabPage'
import { cellOf, floorOf, TURNS, turnScores } from './model'
import { Gap, Score, Strip } from './parts'
import { RunDetail } from './RunDetail'

type Patch = { target?: number; models?: string[]; candidates?: LabCandidate[]; cases?: LabCase[] }
const newId = () => crypto.randomUUID()

export function Bench({ id }: { id: string }) {
  const t = useT()
  const text = useSubjectText()
  const q = useLatest('lab.get', { id }, { scopes: ['lab', 'skills', 'skillhub', 'settings'] })
  const catalog = useLatest('agents.work', {}, { scopes: ['settings', 'agents'] }).data
  const [picked, setPicked] = React.useState<{ candidate: string; model: string } | null>(null)
  const [editing, setEditing] = React.useState<LabCandidate | null>(null)
  const [editingCase, setEditingCase] = React.useState<LabCase | null>(null)
  const [asking, setAsking] = React.useState<LabCandidate | null>(null)
  const b = q.data
  const keep = (next: LabBench | undefined) => next && q.set(next)
  const save = async (patch: Patch) => keep(await act('lab.save', { id, ...patch }))
  const label = (c: Pick<LabCandidate, 'name'>) => c.name || t('lab.current')
  const apply = async (c: LabCandidate) => {
    const next = await act('lab.apply', { id, candidate: c.id })
    keep(next)
    if (next) toast(t('lab.applied', { name: label(c) }), { level: 'ok' })
  }
  const best = b?.best && !b.running ? cellOf(b, b.best.candidate, b.best.model) : undefined
  const shown = b && ((picked && cellOf(b, picked.candidate, picked.model)) ?? (b.running ? undefined : (best ?? b.cells[0])))
  const shownCandidate = shown && b.candidates.find((c) => c.id === shown.candidate)
  const addCase = () => setEditingCase({ id: newId(), title: '', input: '', expect: '' })

  return (
    <ScrollArea className="flex-1">
      <div className={cn(FRAME, 'gap-6 py-6')} data-testid="lab-bench">
        <div>
          <Button variant="ghost" size="sm" onClick={() => go(labRoute())} data-testid="lab-back">
            <ArrowLeft />
            {t('settings.menu.lab')}
          </Button>
        </div>
        {q.error && !b ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {q.error}
          </ErrorLine>
        ) : !b ? (
          <SkeletonList rows={6} />
        ) : (
          <>
            <div className="flex items-end gap-4">
              <div className="min-w-0 flex-1">
                <h1 className="truncate text-title font-semibold text-ink">{text(b).name}</h1>
                <p className={cn('mt-1 truncate text-meta text-ink2', b.path && 'font-mono')}>{b.path ?? text(b).note}</p>
              </div>
              <TargetField value={b.target} onSave={(target) => void save({ target })} />
            </div>

            <Section title={t('lab.matrix')} actions={<RunActions b={b} onRun={() => (setPicked(null), void act('lab.run', { id }).then(keep))} onStop={() => void act('lab.stop', { id }).then(keep)} />}>
              {b.running ? <Progress value={(b.running.done / b.running.total) * 100} label={t('lab.running', b.running)} className="mb-3" /> : null}
              {b.error && !b.running ? (
                <div className="mb-3">
                  <ErrorLine>{t('lab.failed', { message: b.error })}</ErrorLine>
                </div>
              ) : null}
              <Matrix
                b={b}
                best={best ?? null}
                shown={shown ?? null}
                catalog={catalog}
                label={label}
                onPick={setPicked}
                onEdit={setEditing}
                onModels={(next) => void save({ models: next })}
                onRemove={(c) => void save({ candidates: b.candidates.filter((x) => x.id !== c.id) })}
                onAdd={() => setEditing({ id: newId(), name: '', text: b.candidates.find((c) => c.current)?.text ?? '', current: false })}
              />
              <p className="mt-2 text-meta text-ink2">{[t('lab.judge', { model: modelLabel(b.judge) }), b.run_at ? ago(b.run_at) : ''].filter(Boolean).join(' · ')}</p>
            </Section>

            {shown && shownCandidate ? (
              <RunDetail
                b={b}
                cell={shown}
                name={label(shownCandidate)}
                onApply={shownCandidate.current || b.running ? null : () => (b.kind === 'mine' ? setAsking(shownCandidate) : void apply(shownCandidate))}
              />
            ) : null}

            <Section
              title={t('lab.cases')}
              count={b.cases.length}
              actions={
                <Button size="sm" disabled={!!b.running} onClick={addCase} data-testid="lab-add-case">
                  <Plus />
                  {t('lab.case_add')}
                </Button>
              }
            >
              {b.cases.length ? (
                <ListBox data-testid="lab-cases">
                  {b.cases.map((c) => (
                    <div key={c.id} data-case={c.id} className="flex items-start gap-4 px-3 py-2.5">
                      <div className="min-w-0 flex-1">
                        <div className="text-sub font-medium text-ink">{c.title}</div>
                        <p className="mt-0.5 text-meta whitespace-pre-wrap text-ink2">{c.input}</p>
                      </div>
                      <div className="min-w-0 flex-1 text-meta">
                        <div className="text-ink2">{t('lab.expect')}</div>
                        <p className="mt-0.5 whitespace-pre-wrap text-ink">{c.expect}</p>
                      </div>
                      <IconButton size="sm" disabled={!!b.running} label={t('work.edit')} onClick={() => setEditingCase(c)}>
                        <Pencil />
                      </IconButton>
                      <IconButton size="sm" disabled={!!b.running} label={t('lab.remove')} onClick={() => void save({ cases: b.cases.filter((x) => x.id !== c.id) })}>
                        <X />
                      </IconButton>
                    </div>
                  ))}
                </ListBox>
              ) : (
                <EmptyState title={t('lab.case_none')} description={t('lab.case_none_hint')} />
              )}
            </Section>
            {editing ? (
              <CandidateDialog
                candidate={editing}
                label={label(editing)}
                onClose={() => setEditing(null)}
                onSave={async (c) => {
                  const next = await act('lab.save', { id, candidates: b.candidates.some((x) => x.id === c.id) ? b.candidates.map((x) => (x.id === c.id ? c : x)) : [...b.candidates, c] })
                  keep(next)
                  if (next) setEditing(null)
                }}
              />
            ) : null}
            {editingCase ? (
              <CaseDialog
                value={editingCase}
                onClose={() => setEditingCase(null)}
                onSave={(c) => (setEditingCase(null), void save({ cases: b.cases.some((x) => x.id === c.id) ? b.cases.map((x) => (x.id === c.id ? c : x)) : [...b.cases, c] }))}
              />
            ) : null}
            <AlertDialog
              open={!!asking}
              onOpenChange={(o) => !o && setAsking(null)}
              title={t('lab.apply_file')}
              description={t('lab.apply_file_hint', { name: b.name })}
              confirmLabel={t('lab.apply')}
              cancelLabel={t('common.cancel')}
              onConfirm={() => asking && void apply(asking)}
            />
          </>
        )}
      </div>
    </ScrollArea>
  )
}

/** 얼마나 돌릴지와 실행 단추. 점수가 일부만 있으면 나머지만, 모두 있으면 처음부터 돌린다 */
function RunActions({ b, onRun, onStop }: { b: LabBench; onRun: () => void; onStop: () => void }) {
  const t = useT()
  if (b.running)
    return (
      <Button size="sm" onClick={onStop} data-testid="lab-stop">
        <Square />
        {t('lab.stop')}
      </Button>
    )
  const partly = b.missing > 0 && b.missing < b.total
  return (
    <>
      {b.total ? (
        <span className="text-meta text-ink2 tabular-nums" data-testid="lab-plan">
          {partly ? t('lab.plan_left', { n: b.missing, total: b.total }) : t('lab.plan', { candidates: b.candidates.length, models: b.models.length, cases: b.cases.length, turns: TURNS, total: b.total })}
        </span>
      ) : null}
      <Button size="sm" variant="primary" disabled={!b.total} onClick={onRun} data-testid="lab-run">
        <Play />
        {t(partly ? 'lab.run_left' : b.total && !b.missing ? 'lab.run_again' : 'lab.run')}
      </Button>
    </>
  )
}

function TargetField({ value, onSave }: { value: number; onSave: (n: number) => void }) {
  const t = useT()
  const [draft, setDraft] = React.useState(String(value))
  React.useEffect(() => setDraft(String(value)), [value])
  const commit = () => {
    const n = Math.round(Number(draft))
    if (!draft.trim() || !Number.isFinite(n) || n < 0 || n > 100) return setDraft(String(value))
    if (n !== value) onSave(n)
  }
  return (
    <label className="flex shrink-0 items-center gap-2 text-sub text-ink">
      {t('lab.target_score')}
      <Input className="w-16 text-right tabular-nums" inputMode="numeric" value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === 'Enter' && commit()} data-testid="lab-target" />
    </label>
  )
}

const NAME_COL = 'w-52 shrink-0'
const CELL = 'min-w-40 flex-1'

function Matrix({
  b,
  best,
  shown,
  catalog,
  label,
  onPick,
  onEdit,
  onAdd,
  onRemove,
  onModels,
}: {
  b: LabBench
  best: LabCell | null
  shown: LabCell | null
  catalog: ModelCatalog | undefined
  label: (c: LabCandidate) => string
  onPick: (c: { candidate: string; model: string }) => void
  onEdit: (c: LabCandidate) => void
  onAdd: () => void
  onRemove: (c: LabCandidate) => void
  onModels: (next: string[]) => void
}) {
  const t = useT()
  const floor = floorOf(b)
  const planned = b.cases.length * TURNS
  const locked = !!b.running
  const used = (m: string) => b.models.some((x) => splitModel(x).model === splitModel(m).model)
  // 아직 견주지 않은 모델을 먼저, 없으면 쓰던 모델의 다른 노력을 더한다
  const added = modelChoices(catalog)
    .map((c, _, all) => joinModel(switchModel(all, c.model, '', b.models)))
    .filter((m) => !b.models.includes(m))
    .sort((a, z) => Number(used(a)) - Number(used(z)))[0]
  return (
    <div className="overflow-x-auto rounded-lg border border-line bg-panel" data-testid="lab-matrix">
      <div className="flex min-w-fit items-center gap-2 border-b border-line px-3 py-2">
        <span className={cn(NAME_COL, 'text-meta text-ink2')}>{t('lab.candidates')}</span>
        {b.models.map((m) => (
          <span key={m} className={cn(CELL, 'flex items-start gap-1')}>
            <ModelEffortPicker
              layout="stack"
              value={splitModel(m)}
              onChange={(v) => onModels(b.models.map((x) => (x === m ? joinModel(v) : x)))}
              catalog={catalog}
              standing={b.effort}
              taken={b.models.filter((x) => x !== m)}
              disabled={locked}
            />
            <IconButton size="sm" disabled={b.models.length === 1 || locked} label={t('lab.remove')} onClick={() => onModels(b.models.filter((x) => x !== m))}>
              <X />
            </IconButton>
          </span>
        ))}
        <Button size="sm" variant="ghost" className="w-32 shrink-0" disabled={locked || !added} onClick={() => added && onModels([...b.models, added])} data-testid="lab-add-model">
          <Plus />
          {t('lab.model_add')}
        </Button>
      </div>
      {b.candidates.map((c) => (
        <div key={c.id} data-candidate={c.id} className="flex min-w-fit items-stretch gap-2 border-b border-line px-3 py-2">
          <div className={cn(NAME_COL, 'flex flex-col justify-center gap-1')}>
            <span className="truncate text-sub font-medium text-ink">{label(c)}</span>
            <span className="flex items-center gap-1">
              {c.current && c.name ? <Badge tone="accent">{t('lab.in_use')}</Badge> : null}
              <IconButton size="sm" label={t('work.edit')} disabled={!!b.running} onClick={() => onEdit(c)}>
                <Pencil />
              </IconButton>
              {c.current ? null : (
                <IconButton size="sm" label={t('lab.remove')} disabled={!!b.running} onClick={() => onRemove(c)}>
                  <X />
                </IconButton>
              )}
            </span>
          </div>
          {b.models.map((m) => {
            const cell = cellOf(b, c.id, m)
            if (!cell)
              return (
                <div key={m} className={cn(CELL, 'flex items-center justify-center rounded-md border border-dashed border-line py-4 text-meta text-ink2')}>
                  {t('lab.not_run')}
                </div>
              )
            const isBest = cell === best
            const scored = cell.runs.filter((r) => r.score !== null).length
            const failed = cell.runs.length - scored
            const rounds = turnScores(cell)
            return (
              <button
                key={m}
                type="button"
                data-cell={`${c.id} ${m}`}
                data-best={isBest || undefined}
                aria-pressed={cell === shown}
                onClick={() => onPick({ candidate: c.id, model: m })}
                className={cn(CELL, 'flex cursor-default flex-col gap-1 rounded-md border px-2.5 py-2 text-left hover:bg-hover focus-visible:-outline-offset-2', isBest ? 'border-accent' : 'border-line', cell === shown && 'bg-selected')}
              >
                {cell.score === null ? (
                  <span className="flex flex-col gap-1 py-1 text-meta tabular-nums">
                    <span className="text-ink">{t('lab.partial', { done: scored, total: planned })}</span>
                    {failed ? <span className="text-danger">{t('lab.failed_count', { n: failed })}</span> : null}
                  </span>
                ) : (
                  <>
                    <span className="flex items-baseline gap-2">
                      <Score value={cell.score} big />
                      <Gap score={cell.score} target={b.target} />
                      {isBest ? <Badge tone="accent" className="ml-auto self-center">{t('lab.best')}</Badge> : null}
                    </span>
                    <Strip scores={rounds} target={b.target} floor={floor} label={t('lab.strip', { scores: rounds.join(' · '), target: b.target })} />
                    <span className="text-min text-ink2 tabular-nums">{t('lab.four', { scores: rounds.join(' · ') })}</span>
                  </>
                )}
              </button>
            )
          })}
          <span className="w-32 shrink-0" />
        </div>
      ))}
      <div className="px-2 py-1.5">
        <Button size="sm" variant="ghost" disabled={!!b.running} onClick={onAdd} data-testid="lab-add-candidate">
          <Plus />
          {t('lab.candidate_add')}
        </Button>
      </div>
    </div>
  )
}

function CandidateDialog({ candidate, label, onClose, onSave }: { candidate: LabCandidate; label: string; onClose: () => void; onSave: (c: LabCandidate) => Promise<void> }) {
  const t = useT()
  const [name, setName] = React.useState(candidate.name)
  const [text, setText] = React.useState(candidate.text)
  const [busy, setBusy] = React.useState(false)
  const submit = async () => {
    setBusy(true)
    await onSave({ ...candidate, name: name.trim(), text })
    setBusy(false)
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="lg"
        title={candidate.name || candidate.current ? label : t('lab.candidate_add')}
        description={t(candidate.current ? 'lab.candidate_current_hint' : 'lab.candidate_hint')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={busy || candidate.current || !name.trim() || !text.trim()} onClick={() => void submit()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {candidate.current && !candidate.name ? null : (
            <Field label={t('lab.candidate_name')} htmlFor="lab-name">
              <Input id="lab-name" autoFocus={!candidate.name} disabled={candidate.current} value={name} onChange={(e) => setName(e.target.value)} />
            </Field>
          )}
          <Field label={t('lab.candidate_text')} htmlFor="lab-text">
            <Textarea id="lab-text" rows={12} className="text-sub" disabled={candidate.current} value={text} onChange={(e) => setText(e.target.value)} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function CaseDialog({ value, onClose, onSave }: { value: LabCase; onClose: () => void; onSave: (c: LabCase) => void }) {
  const t = useT()
  const [c, setC] = React.useState(value)
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={value.title || t('lab.case_add')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!c.title.trim() || !c.input.trim() || !c.expect.trim()} onClick={() => onSave(c)}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('lab.case_title')} htmlFor="case-title">
            <Input id="case-title" value={c.title} onChange={(e) => setC({ ...c, title: e.target.value })} />
          </Field>
          <Field label={t('lab.case_input')} htmlFor="case-input">
            <Textarea id="case-input" rows={4} value={c.input} onChange={(e) => setC({ ...c, input: e.target.value })} />
          </Field>
          <Field label={t('lab.expect')} hint={t('lab.expect_hint')} htmlFor="case-expect">
            <Textarea id="case-expect" rows={4} value={c.expect} onChange={(e) => setC({ ...c, expect: e.target.value })} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}
