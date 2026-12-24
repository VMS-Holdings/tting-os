// Run 의 결과: 요약이나 초안 · 질문. 새 결과는 기록 끝에 펼쳐 두고, 다시 시킨 뒤에는 나온 자리에 한 줄로 접는다
import { Button, cn, type FileRef, Input, Markdown, QuestionCard, toast } from '@tting-task-manager/ui'
import { ChevronRight } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Run } from '../../api-types'
import { dayTime, useT } from '../../i18n'
import { useDrafts } from '../../parts/draft'
import { openChatPath } from '../../parts/files'
import { act } from '../../shell/data'
import { answerText, nextBlank } from './answers'
import { firstLine, type Report } from './blocks'
import { useWrittenFiles } from './written-files'

export const hasResult = (run: Run) => !!run.summary || !!run.draft_body || run.questions.length > 0

const openRef = (ref: FileRef) => void openChatPath(ref.path)

/** 보고한 단계를 기록에서 못 찾으면 상태로 짐작한다 */
const isDraft = (run: Run, report: Report | null) => !!run.draft_body && (report?.draft ?? (run.waiting_for === 'draft' || !run.summary))

/** `onReplied` 가 없으면 지난 결과다: 접힌 줄이 제목을 이미 보였고 답할 수 없다. `children` 은 결과와 질문 사이에 놓인다 */
export function RunResult({ run, report, onReplied, children }: { run: Run; report: Report | null; onReplied?: () => void; children?: React.ReactNode }) {
  const t = useT()
  const draft = isDraft(run, report)
  const fileTitle = React.useCallback((path: string) => t('chat.path_open', { path }), [t])
  const findFile = useWrittenFiles(run.session_id)
  const text = draft ? run.draft_body : run.summary
  return (
    <div className="flex flex-col gap-2">
      {text ? (
        <div data-testid="run-result" className="rounded-md border border-line bg-bg px-3 py-2">
          {onReplied ? <div className="mb-1 text-meta font-semibold text-ink2">{(draft && run.draft_title) || t('chat.result')}</div> : null}
          <Markdown compact onLink={(h) => void openUrl(h)} onFile={openRef} findFile={findFile()} fileTitle={fileTitle}>
            {text}
          </Markdown>
        </div>
      ) : null}
      {children}
      <Questions run={run} onReplied={onReplied} />
    </div>
  )
}

export function PastResult({ run, report }: { run: Run; report: Report | null }) {
  const t = useT()
  const [open, setOpen] = React.useState(false)
  const title = isDraft(run, report) ? run.draft_title : firstLine(run.summary ?? '') || run.questions[0]?.question
  return (
    <div data-testid="past-result" className="mt-2 min-w-0">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="tap-target flex h-8 w-full min-w-0 cursor-default items-center gap-2 rounded-md border border-line px-2 text-left text-meta text-ink2 hover:bg-hover"
      >
        <ChevronRight className={cn('size-3.5 shrink-0 transition-transform', open && 'rotate-90')} />
        <span className="shrink-0 font-medium">{t('chat.past_result')}</span>
        <span className="min-w-0 flex-1 truncate">{title}</span>
        {report ? <span className="shrink-0 tabular-nums">{dayTime(report.at)}</span> : null}
      </button>
      {open ? (
        <div className="mt-2">
          <RunResult run={run} report={report} />
        </div>
      ) : null}
    </div>
  )
}

/** 질문과 답 칸. 질문이 여럿이면 답을 모아 한 번에 보낸다 */
function Questions({ run, onReplied }: { run: Run; onReplied?: () => void }) {
  const t = useT()
  const inputs = React.useRef<(HTMLInputElement | null)[]>([])
  const sending = React.useRef(false)
  const keys = run.questions.map((_, i) => `answer:${run.id}:${i + 1}`)
  const [answers, setAnswer] = useDrafts(keys)
  const total = answers.length
  const written = answers.filter((a) => a.trim()).length
  const send = async () => {
    const text = answerText(answers, t('chat.q_unanswered'))
    if (!text || sending.current) return
    sending.current = true
    const ok = await act('runs.reply', { run: run.id, text })
    sending.current = false
    if (!ok) return
    for (const k of keys) setAnswer(k, '')
    toast(t('chat.answered'), { level: 'ok' })
    onReplied?.()
  }
  /** 빈칸이 남았으면 그 칸으로 간다. 일부만 보내는 것은 단추로 한다 */
  const enter = (i: number) => {
    const blank = nextBlank(answers, i)
    if (blank === null) void send()
    else inputs.current[blank]?.focus()
  }
  const button = (label: string) => (
    <Button size="sm" disabled={!written} onClick={() => void send()}>
      {label}
    </Button>
  )
  return (
    <>
      {run.questions.map((q, i) => (
        <QuestionCard key={i} n={i + 1} question={q.question} why={q.why} assumed={q.assumed} labels={{ why: t('chat.q_why'), assumed: t('chat.q_assumed') }}>
          {onReplied ? (
            <div className="flex gap-1.5">
              <Input
                ref={(el) => void (inputs.current[i] = el)}
                size="sm"
                value={answers[i]}
                placeholder={t('chat.answer_placeholder')}
                onChange={(e) => setAnswer(keys[i]!, e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && !e.nativeEvent.isComposing) enter(i)
                }}
              />
              {total === 1 ? button(t('chat.answer')) : null}
            </div>
          ) : null}
        </QuestionCard>
      ))}
      {onReplied && total > 1 ? (
        <div className="flex items-center justify-end gap-2">
          {written && written < total ? <span className="min-w-0 text-meta text-ink2">{t('chat.answers_blank')}</span> : null}
          {button(t('chat.send_answers', { n: written, total }))}
        </div>
      ) : null}
    </>
  )
}
