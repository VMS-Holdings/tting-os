// Run 의 결과: 요약이나 초안 · 질문. 새 결과는 기록 끝에 펼쳐 두고, 다시 시킨 뒤에는 나온 자리에 한 줄로 접는다
import { Button, cn, type FileRef, Input, Markdown, QuestionCard, toast } from '@tting-task-manager/ui'
import { ChevronRight } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Run } from '../../api-types'
import { dayTime, useT } from '../../i18n'
import { useDraft } from '../../parts/draft'
import { openChatPath } from '../../parts/files'
import { act } from '../../shell/data'
import { firstLine, type Report } from './blocks'
import { useWrittenFiles } from './written-files'

export const hasResult = (run: Run) => !!run.summary || !!run.draft_body || run.questions.length > 0

const openRef = (ref: FileRef) => void openChatPath(ref.path)

/** 보고한 단계를 기록에서 못 찾으면 상태로 짐작한다 */
const isDraft = (run: Run, report: Report | null) => !!run.draft_body && (report?.draft ?? (run.waiting_for === 'draft' || !run.summary))

/** `onReplied` 가 없으면 지난 결과다: 접힌 줄이 제목을 이미 보였고 답할 수 없다 */
export function RunResult({ run, report, onReplied }: { run: Run; report: Report | null; onReplied?: () => void }) {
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
      {run.questions.map((q, i) => (
        <QuestionCard key={i} n={i + 1} question={q.question} why={q.why} assumed={q.assumed} labels={{ why: t('chat.q_why'), assumed: t('chat.q_assumed') }}>
          {onReplied ? <Answer run={run} n={i + 1} onReplied={onReplied} /> : null}
        </QuestionCard>
      ))}
    </div>
  )
}

export function PastResult({ run, report }: { run: Run; report: Report | null }) {
  const t = useT()
  const [open, setOpen] = React.useState(false)
  const title = isDraft(run, report) ? run.draft_title : firstLine(run.summary ?? '')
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

function Answer({ run, n, onReplied }: { run: Run; n: number; onReplied: () => void }) {
  const t = useT()
  const [text, setText] = useDraft(`answer:${run.id}:${n}`)
  const send = async () => {
    if (!text.trim()) return
    if (await act('runs.reply', { run: run.id, text: `Q${n}: ${text.trim()}` })) {
      setText('')
      toast(t('chat.answered'), { level: 'ok' })
      onReplied()
    }
  }
  return (
    <div className="flex gap-1.5">
      <Input
        size="sm"
        value={text}
        placeholder={t('chat.answer_placeholder')}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.nativeEvent.isComposing) void send()
        }}
      />
      <Button size="sm" disabled={!text.trim()} onClick={() => void send()}>
        {t('chat.answer')}
      </Button>
    </div>
  )
}
