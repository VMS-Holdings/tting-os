// 펼친 Run 작업대: Run 고르기 · 다시 시작 · 결과물 · 받아들이기 · 기록 · 질문 (Run 이 바뀌면 새로 그린다). 후속 지시 · 모델 바꾸기 · 코멘트 보내기는 칸 아래 입력에서 한다
import {
  AlertDialog,
  Banner,
  Button,
  Dot,
  DragTabs,
  IconButton,
  KeyValue,
  type PaneControl,
  PaneHead,
  Segmented,
  Status,
  toast,
} from '@tting-task-manager/ui'
import { ArrowLeft, Check, FileStack, MessageSquareText, RotateCcw, RotateCw, Square, Trash2 } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Preview, Run } from '../../api-types'
import { ago, useT } from '../../i18n'
import { modelLabel } from '../../parts/models'
import { OutputCard } from '../../parts/preview/cards'
import { kindIcon, OutputView } from '../../parts/preview/OutputView'
import { roleLabel, useRoles } from '../../parts/roles'
import { LiveBadge } from '../../parts/task'
import { WorkPlaceLine } from '../../parts/work-place'
import { act } from '../../shell/data'
import { lastReport, resultPlace, seqAt } from './blocks'
import { ChatPane } from './ChatPane'
import { DeleteRunDialog } from './DeleteRun'
import { PrBadge } from './PrBadge'
import { runPrs } from './prs'
import { canRestart, canRestartSession, runLive, runNames, runStateLabel, runTone, stopError, waitingKind } from './runs'
import { RoomComposer } from './RoomComposer'
import { TokenMeter } from './TokenMeter'
import { hasTokens } from './token-usage'
import { RunKnowledge } from './RunKnowledge'
import type { RunDrag } from './RunList'
import { hasResult, PastResult, RunResult } from './RunResult'
import { runGoal, useDraft } from './task-desc'
import { DraftActions, InlineMarkdown } from './TaskDescription'
import { useSession } from './useSession'

/** 이보다 좁은 칸은 머리 줄을, 낮은 칸은 Run 의 정보를 줄인다 (px) */
const NARROW = 560
const SHORT = 560

export function RunBench({
  taskRef,
  runs,
  run,
  outputs,
  active,
  reload,
  pane,
  tools,
  onBack,
  onRun,
  outputsOpen,
  dragOf,
  outputDrag,
}: {
  taskRef: string
  runs: Run[]
  run: Run
  outputs: Preview[]
  active: boolean
  reload: () => void
  pane?: PaneControl
  tools?: React.ReactNode
  /** Run 목록으로. 없으면 돌아갈 목록이 없는 자리다 (작업 현황) */
  onBack?: () => void
  onRun: (id: string) => void
  /** 결과물 칸이 옆에 열려 있다: 이 칸은 기록부터 보인다 */
  outputsOpen?: boolean
  /** 탭 · 결과물 카드를 끌어 칸에 놓으면 거기에 열린다 */
  dragOf?: (run: Run, label: string) => RunDrag
  outputDrag?: (p: Preview) => RunDrag
}) {
  const t = useT()
  const names = React.useMemo(() => runNames(runs), [runs])
  const name = names.get(run.id) ?? ''
  const view = useSession(run.session_id, active)
  const roles = useRoles(active && !!run.role)
  const mine = React.useMemo(() => outputs.filter((p) => p.run_id === run.id), [outputs, run.id])
  const report = React.useMemo(() => lastReport(view.messages), [view.messages])
  const place = React.useMemo(() => resultPlace(view.messages), [view.messages])
  const past = hasResult(run) && (runLive(run.state) || place.past)
  const made = React.useMemo(() => {
    const files = mine.map((p) => (p.seq === null ? { ...p, seq: seqAt(view.messages, p.created_at) } : p))
    return past ? [{ id: 'past-result', seq: place.seq, past: true as const }, ...files] : files
  }, [past, place, mine, view.messages])
  const [picked, setMode] = React.useState<'chat' | 'preview' | null>(null)
  const mode = picked ?? (mine.length && run.waiting_for && !outputsOpen ? 'preview' : 'chat')
  const [file, setFile] = React.useState<string | null>(null)
  const [discard, setDiscard] = React.useState(false)
  const [deleting, setDeleting] = React.useState(false)
  // 연 뒤에 끝난 것도 보고 있으면 본 것이다
  const unseen = !run.seen_at || (!!run.finished_at && run.seen_at < run.finished_at)
  React.useEffect(() => {
    if (unseen && active) void act('runs.seen', { run: run.id })
  }, [run.id, unseen, active])

  const doAct = async (m: 'runs.restart' | 'runs.restart_session' | 'runs.accept' | 'runs.stop' | 'runs.discard', done: string) => {
    if ((await act(m, { run: run.id })) !== undefined) {
      toast(done, { level: 'ok' })
      reload()
      view.reload()
    }
  }
  const editingGoal = !!useDraft(runGoal, run.id)
  const state = runStateLabel(run.state)
  const previewing = mode === 'preview' && mine.length > 0
  const reply = async (text: string, files: string[]) => {
    const r = await act('runs.reply', { run: run.id, text, ...(files.length ? { files } : {}) })
    if (r) setMode('chat')
    reload()
    return r
  }
  const setModel = async (model: string) => {
    if (await act('runs.set_model', { run: run.id, model })) {
      toast(t('chat.run_model_changed', { model: modelLabel(model) }), { level: 'ok' })
      reload()
    }
  }
  /** 기록과 결과물을 바꾸는 단추. 칸이 좁으면 머리 줄에서 아래 줄로 내린다 */
  const narrow = !!pane && pane.rect.w < NARROW
  const short = !!pane?.many && pane.rect.h < SHORT
  const switcher = mine.length ? (
    <Segmented
      aria-label={t('chat.outputs')}
      value={mode}
      onChange={setMode}
      options={[
        { value: 'chat', label: t('chat.transcript'), icon: <MessageSquareText /> },
        { value: 'preview', label: t('chat.outputs_n', { n: mine.length }), icon: <FileStack /> },
      ]}
    />
  ) : null
  const sorted = [...runs].sort((a, b) => a.started_at.localeCompare(b.started_at))

  return (
    <div className="flex h-full min-h-0 flex-col bg-bg">
      <PaneHead
        {...pane?.grip({ title: name })}
        leading={
          <>
            {onBack ? (
              <Button size="sm" variant="ghost" className="-ml-2" onClick={onBack} data-testid="back-runs">
                <ArrowLeft />
                {t('chat.runs')}
              </Button>
            ) : null}
            <div className="no-scrollbar min-w-0 overflow-x-auto">
              <DragTabs
                aria-label={t('chat.runs')}
                value={run.id}
                onChange={onRun}
                tabs={sorted.map((r) => {
                  const label = names.get(r.id) ?? ''
                  return {
                    value: r.id,
                    label: (
                      <>
                        <Dot tone={waitingKind(r) ? 'accent' : runTone(r.state)} />
                        {label}
                      </>
                    ),
                    drag: dragOf?.(r, label),
                  }
                })}
              />
            </div>
          </>
        }
        actions={
          <>
            {narrow ? null : switcher}
            {tools}
          </>
        }
      />

      <div className="flex shrink-0 flex-col gap-2 border-b border-line px-4 py-3">
        <div className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <div className="flex min-h-7 items-center gap-2">
              <span data-testid="run-name" className="min-w-0 truncate text-sub font-semibold text-ink">{name}</span>
              {state ? <Status tone={runTone(run.state)} pulse={runLive(run.state)} label={state} /> : null}
              <LiveBadge kind={view.approvals.length ? 'approval' : waitingKind(run)} />
            </div>
          </div>
          <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
            {runLive(run.state) ? (
              <Button size="sm" variant="ghost" onClick={() => void doAct('runs.stop', t('chat.stopped'))}>
                <Square />
                {t('chat.stop_run')}
              </Button>
            ) : null}
            {canRestartSession(run) ? (
              <Button size="sm" onClick={() => void doAct('runs.restart_session', t('chat.restarted_session'))}>
                <RotateCw />
                {t('chat.restart_session')}
              </Button>
            ) : null}
            {canRestart(run.state) ? (
              <Button size="sm" onClick={() => void doAct('runs.restart', t('chat.restarted'))}>
                <RotateCcw />
                {t('chat.restart')}
              </Button>
            ) : null}
            {waitingKind(run) === 'result' ? (
              <>
                <Button size="sm" variant="ghost" onClick={() => setDiscard(true)}>
                  {t('chat.discard')}
                </Button>
                <Button size="sm" variant="primary" onClick={() => void doAct('runs.accept', t('chat.accepted'))} data-testid="accept-run">
                  <Check />
                  {t('chat.accept')}
                </Button>
              </>
            ) : null}
            <IconButton label={t('chat.delete_run')} size="sm" onClick={() => setDeleting(true)}>
              <Trash2 />
            </IconButton>
          </div>
        </div>
        {previewing ? null : run.task_status === 'done' ? (
          <p className="line-clamp-2 text-sub text-ink2">{run.note}</p>
        ) : (
          <div className="@container flex flex-col">
            <InlineMarkdown
              key={run.id}
              store={runGoal}
              id={run.id}
              text={run.note ?? ''}
              label={t('chat.run_goal')}
              placeholder={t('chat.run_goal_empty')}
              required
              lines
              onSaved={reload}
              className="-mx-2 max-h-60 min-h-16 overflow-y-auto px-2"
              readClassName="min-h-0 py-0.5"
              data-testid="run-goal"
            />
            {editingGoal ? (
              <div className="mt-1.5 flex items-center justify-end gap-3">
                <span className="min-w-0 flex-1 text-meta text-ink2">{run.state === 'queued' ? null : t(run.state === 'planning' || run.state === 'working' ? 'chat.run_goal_hint_live' : 'chat.run_goal_hint')}</span>
                <DraftActions store={runGoal} id={run.id} onSaved={reload} required />
              </div>
            ) : null}
          </div>
        )}
        {narrow && switcher ? <div className="self-start">{switcher}</div> : null}
        {/* 결과물을 볼 때와 낮은 칸에서는 자리를 아래에 준다 */}
        {previewing || short ? null : (
          <KeyValue
            className="text-meta"
            rows={[
              { k: t('common.model'), v: modelLabel(run.model ?? view.session?.model) || '—' },
              ...(run.role ? [{ k: t('chat.role'), v: roleLabel(run.role, roles) }] : []),
              { k: t('explorer.place'), v: <WorkPlaceLine task={taskRef} run={run.id} active={active} label={false} /> },
              ...runPrs(run).map((p) => ({
                k: 'PR',
                v: (
                  <span className="inline-flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5" data-testid="run-pr">
                    <Button variant="link" size="sm" onClick={() => void openUrl(p.url)}>{p.url}</Button>
                    {p.state ? <PrBadge pr={p} bare /> : null}
                  </span>
                ),
              })),
              { k: t('chat.updated'), v: ago(run.updated_at) },
              ...(view.session && hasTokens(view.session) ? [{ k: t('chat.tokens'), v: <TokenMeter session={view.session} name={name} detailed /> }] : []),
            ]}
          />
        )}
        {stopError(run) ? <Banner tone="danger" title={t('chat.run_stopped_title')}>{stopError(run)}</Banner> : null}
      </div>

      <div className="min-h-0 flex-1">
        {previewing ? (
          <OutputView task={taskRef} items={mine} value={file} onChange={setFile} runs={runs} active={active} widens={!!pane} onSent={() => (reload(), view.reload())} dragOf={outputDrag} />
        ) : (
          <ChatPane
            session={run.session_id}
            view={view}
            live={runLive(run.state)}
            after={hasResult(run) && !past && !view.loading ? <RunResult run={run} report={report} onReplied={() => { reload(); view.reload() }}><RunKnowledge run={run.id} active={active} /></RunResult> : undefined}
            docked
            outputs={made}
            renderOutput={(p) => ('past' in p ? <PastResult run={run} report={report} /> : <OutputCard preview={p} icon={kindIcon(p.kind)} onOpen={() => (setFile(p.id), setMode('preview'))} drag={outputDrag?.(p)} />)}
          />
        )}
      </div>
      <RoomComposer
        data-testid="run-composer"
        draft={`run:${run.id}`}
        view={view}
        active={active}
        placeholder={t('chat.run_placeholder')}
        send={reply}
        comments={{ task: taskRef, to: `run:${run.id}` }}
        stop={runLive(run.state) ? () => void doAct('runs.stop', t('chat.stopped')) : undefined}
        model={{ value: run.model ?? view.session?.model ?? null, area: 'run', effort: roles.find((r) => r.name === run.role)?.effort, onChange: (m) => void setModel(m) }}
      />
      <AlertDialog
        open={discard}
        onOpenChange={setDiscard}
        title={t('chat.discard_title')}
        description={t('chat.discard_body')}
        confirmLabel={t('chat.discard')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void doAct('runs.discard', t('chat.discarded'))}
      />
      <DeleteRunDialog
        run={deleting ? run : null}
        onClose={() => setDeleting(false)}
        onDeleted={() => {
          onBack?.()
          reload()
        }}
      />
    </div>
  )
}
