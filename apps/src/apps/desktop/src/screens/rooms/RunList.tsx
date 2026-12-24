// TaskBench 오른쪽: + New run 폼 · 상태별 Run 카드
import { Badge, Button, EmptyState, Field, IconButton, MarkdownArea, type PaneControl, type PaneDragProps, PaneHead, RunCard, ScrollArea, Section, Select, SkeletonList } from '@tting-task-manager/ui'
import { Bot, Plus, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { Preview, Run } from '../../api-types'
import { ago, useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { joinModel, modelLabel, splitModel } from '../../parts/models'
import { roleOptions, useRoles } from '../../parts/roles'
import { LiveBadge } from '../../parts/task'
import { WorkPlaceLine } from '../../parts/work-place'
import { act, useLatest } from '../../shell/data'
import { go, taskRoute } from '../../shell/nav'
import { DeleteRunDialog } from './DeleteRun'
import { PrBadge } from './PrBadge'
import { runPrs, sortRuns } from './prs'
import { contextPercent } from './token-usage'
import { groupKey, type RunGroup, runGroup, runLetters, runLive, runStateLabel, runTitle, runTone, waitingKind } from './runs'

const GROUPS: RunGroup[] = ['live', 'check', 'done', 'stopped']

export type RunDrag = PaneDragProps

export function RunList({
  taskRef,
  runs,
  loading,
  selected,
  onStarted,
  active,
  outputs,
  pane,
  tools,
  dragOf,
}: {
  taskRef: string
  /** 이 할 일의 결과물 (Run 카드에 수) */
  outputs?: Preview[]
  runs: Run[] | undefined
  loading: boolean
  selected?: string
  onStarted: () => void
  active: boolean
  pane?: PaneControl
  tools?: React.ReactNode
  /** Run 카드를 끌어 칸에 놓으면 거기에 열린다 */
  dragOf?: (run: Run, label: string) => RunDrag
}) {
  const t = useT()
  const [adding, setAdding] = React.useState(false)
  const [deleting, setDeleting] = React.useState<Run | null>(null)
  const letters = React.useMemo(() => runLetters(runs ?? []), [runs])
  return (
    <div className="flex h-full min-h-0 flex-col bg-bg">
      <PaneHead
        {...pane?.grip({ title: t('chat.runs') })}
        title={t('chat.runs')}
        count={runs?.length ?? 0}
        actions={
          <>
            <Button size="sm" variant={adding ? 'ghost' : 'secondary'} onClick={() => setAdding((a) => !a)} data-testid="new-run">
              <Plus />
              {t('chat.new_run')}
            </Button>
            {tools}
          </>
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
              const list = sortRuns(runs.filter((r) => runGroup(r) === g), g)
              if (!list.length) return null
              return (
                <Section key={g} title={t(groupKey(g))} count={list.length} bodyClassName="flex flex-col gap-2">
                  {list.map((r) => (
                    <RunCard
                      key={r.id}
                      data-testid="run-card"
                      label={t('chat.run_label', { n: letters.get(r.id) ?? '' })}
                      title={runTitle(r)}
                      tone={runTone(r.state)}
                      pulse={runLive(r.state)}
                      stateLabel={runStateLabel(r.state)}
                      selected={selected === r.id}
                      onClick={() => go(taskRoute(taskRef, r.id))}
                      drag={dragOf?.(r, t('chat.run_label', { n: letters.get(r.id) ?? '' }))}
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
                          {r.context ? <span className="tabular-nums">{t('chat.tokens_context_pct', { pct: Math.round(contextPercent(r.context) ?? 0) })}</span> : null}
                          <span>{ago(r.updated_at)}</span>
                          {runPrs(r).map((p) => (
                            <PrBadge key={p.url} pr={p} />
                          ))}
                        </>
                      }
                      error={r.last_error ?? undefined}
                      corner={
                        <IconButton label={t('chat.delete_run')} size="sm" onClick={() => setDeleting(r)}>
                          <Trash2 />
                        </IconButton>
                      }
                    />
                  ))}
                </Section>
              )
            })
          )}
        </div>
      </ScrollArea>
      <DeleteRunDialog
        run={deleting}
        onClose={() => setDeleting(null)}
        onDeleted={(r) => {
          if (selected === r.id) go(taskRoute(taskRef))
          onStarted()
        }}
      />
    </div>
  )
}

function NewRunForm({ taskRef, active, onClose, onStarted }: { taskRef: string; active: boolean; onClose: () => void; onStarted: () => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {}, { active })
  const roles = useRoles(active)
  const [note, setNote] = React.useState('')
  const [role, setRole] = React.useState('developer')
  const [picked, setPicked] = React.useState<string>()
  const [busy, setBusy] = React.useState(false)
  const own = roles.find((r) => r.name === role)
  const area = agents.data?.areas.run
  const start = async () => {
    setBusy(true)
    const r = await act('runs.start', { task: taskRef, note: note.trim(), role, model: picked })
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
        <Field label={t('chat.role')} className="col-span-2">
          <Select
            size="sm"
            aria-label={t('chat.role')}
            value={role}
            onValueChange={setRole}
            options={roleOptions(roles)}
          />
        </Field>
        <ModelEffortPicker layout="fields" value={splitModel(picked ?? (own?.model || area?.model))} onChange={(v) => setPicked(joinModel(v))} catalog={agents.data} standing={own?.effort || area?.effort} />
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
