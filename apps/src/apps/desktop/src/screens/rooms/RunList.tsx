// TaskBench 오른쪽: + New run 폼 · 상태별 Run 카드
import { Badge, Button, EmptyState, Field, MarkdownArea, ModelPicker, PaneHead, RunCard, ScrollArea, Section, Select, SkeletonList } from '@tting-task-manager/ui'
import { Bot, Plus } from 'lucide-react'
import * as React from 'react'
import type { Preview, Run } from '../../api-types'
import { ago, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { roleOptions, useRoles } from '../../parts/roles'
import { LiveBadge } from '../../parts/task'
import { WorkPlaceLine } from '../../parts/work-place'
import { act, useLatest } from '../../shell/data'
import { go, taskRoute } from '../../shell/nav'
import { groupKey, type RunGroup, runGroup, runLetters, runLive, runStateLabel, runTitle, runTone, waitingKind } from './runs'

const GROUPS: RunGroup[] = ['live', 'check', 'done', 'stopped']

export function RunList({
  taskRef,
  runs,
  loading,
  selected,
  onStarted,
  active,
  outputs,
}: {
  taskRef: string
  /** 이 할 일의 결과물 (Run 카드에 수) */
  outputs?: Preview[]
  runs: Run[] | undefined
  loading: boolean
  selected?: string
  onStarted: () => void
  active: boolean
}) {
  const t = useT()
  const [adding, setAdding] = React.useState(false)
  const letters = React.useMemo(() => runLetters(runs ?? []), [runs])
  return (
    <div className="flex h-full min-h-0 flex-col bg-bg">
      <PaneHead
        title={t('chat.runs')}
        count={runs?.length ?? 0}
        actions={
          <Button size="sm" variant={adding ? 'ghost' : 'secondary'} onClick={() => setAdding((a) => !a)} data-testid="new-run">
            <Plus />
            {t('chat.new_run')}
          </Button>
        }
      />
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-4 p-3">
          {adding ? <NewRunForm taskRef={taskRef} active={active} onClose={() => setAdding(false)} onStarted={onStarted} /> : null}
          {!runs && loading ? (
            <SkeletonList rows={3} />
          ) : !runs?.length ? (
            adding ? null : <EmptyState compact icon={<Bot />} title={t('chat.no_runs')} description={t('chat.no_runs_hint')} />
          ) : (
            GROUPS.map((g) => {
              const list = runs.filter((r) => runGroup(r) === g).sort((a, b) => b.updated_at.localeCompare(a.updated_at))
              if (!list.length) return null
              return (
                <Section key={g} title={t(groupKey(g))} count={list.length} bodyClassName="flex flex-col gap-2">
                  {list.map((r) => (
                    <RunCard
                      key={r.id}
                      label={t('chat.run_label', { n: letters.get(r.id) ?? '' })}
                      title={runTitle(r)}
                      tone={runTone(r.state)}
                      pulse={runLive(r.state)}
                      stateLabel={runStateLabel(r.state)}
                      selected={selected === r.id}
                      onClick={() => go(taskRoute(taskRef, r.id))}
                      badges={
                        <>
                          <LiveBadge kind={waitingKind(r)} n={waitingKind(r) === 'question' ? r.questions.length : 1} />
                          {waitingKind(r) === 'result' && r.questions.length ? <LiveBadge kind="question" n={r.questions.length} /> : null}
                          {outputs?.some((p) => p.run_id === r.id) ? (
                            <Badge tone="outline">{t('chat.outputs_n', { n: outputs.filter((p) => p.run_id === r.id).length })}</Badge>
                          ) : null}
                        </>
                      }
                      meta={
                        <>
                          <span>{modelLabel(r.model)}</span>
                          {r.branch ? <span className="truncate font-mono text-min">{r.branch}</span> : null}
                          <span>{ago(r.updated_at)}</span>
                        </>
                      }
                      error={r.last_error ?? undefined}
                    />
                  ))}
                </Section>
              )
            })
          )}
        </div>
      </ScrollArea>
    </div>
  )
}

function NewRunForm({ taskRef, active, onClose, onStarted }: { taskRef: string; active: boolean; onClose: () => void; onStarted: () => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {}, { active })
  const roles = useRoles(active)
  const [note, setNote] = React.useState('')
  const [role, setRole] = React.useState('developer')
  const [model, setModel] = React.useState<string>()
  const [busy, setBusy] = React.useState(false)
  React.useEffect(() => {
    if (!model && agents.data) setModel(agents.data.system_models.run || agents.data.system_models.conversation)
  }, [agents.data, model])
  const start = async () => {
    setBusy(true)
    const r = await act('runs.start', { task: taskRef, note: note.trim(), role, model })
    setBusy(false)
    if (r) {
      setNote('')
      onClose()
      onStarted()
      go(taskRoute(taskRef, r.id))
    }
  }
  return (
    <div className="flex flex-col gap-3 rounded-lg border border-line bg-panel p-3">
      <div className="grid grid-cols-2 gap-2">
        <Field label={t('chat.role')}>
          <Select
            size="sm"
            aria-label={t('chat.role')}
            value={role}
            onValueChange={setRole}
            options={roleOptions(roles)}
          />
        </Field>
        <Field label={t('common.model')}>
          <ModelPicker
            className="w-full"
            value={model}
            onChange={setModel}
            models={modelOptions(withCurrent(agents.data?.chat_models ?? [], model))}
            labels={pickerLabels(t('common.model'), t('chat.engine_locked'))}
            aria-label={t('common.model')}
          />
        </Field>
      </div>
      <Field label={t('chat.spec')} hint={t('chat.spec_hint')} htmlFor="run-spec">
        <MarkdownArea
          id="run-spec"
          label={t('chat.spec')}
          value={note}
          onChange={setNote}
          placeholder={t('chat.spec_placeholder')}
          onSubmit={() => note.trim() && void start()}
          className="min-h-24 max-h-80"
        />
      </Field>
      <WorkPlaceLine task={taskRef} active={active} />
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={onClose}>
          {t('common.cancel')}
        </Button>
        <Button size="sm" variant="primary" disabled={!note.trim() || busy} onClick={() => void start()}>
          {t('chat.start_run')}
        </Button>
      </div>
    </div>
  )
}
