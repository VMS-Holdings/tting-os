// 고른 칸의 속: 문제마다 네 번의 점수, 누른 점수의 답과 채점 까닭, 그리고 그 글로 바꾸기.
import { Button, ErrorLine, Markdown, Section, SkeletonList, cn } from '@tting-task-manager/ui'
import * as React from 'react'
import type { LabBench, LabCell } from '../../api-types'
import { useT } from '../../i18n'
import { modelLabel } from '../../parts/models'
import { useLatest } from '../../shell/data'
import { DASH } from '../skills/parts'
import { runOf, TURNS } from './model'

const ROUNDS = Array.from({ length: TURNS }, (_, i) => i)

export function RunDetail({ b, cell, name, onApply }: { b: LabBench; cell: LabCell; name: string; onApply: (() => void) | null }) {
  const t = useT()
  const [at, setAt] = React.useState<{ case: string; turn: number } | null>(null)
  const run = (at && runOf(cell, at.case, at.turn)) ?? cell.runs[0]
  const picked = b.cases.find((c) => c.id === run?.case)
  if (!run || !picked) return null
  return (
    <Section
      title={`${name} · ${modelLabel(cell.model)}`}
      actions={
        onApply ? (
          <Button size="sm" onClick={onApply} data-testid="lab-apply">
            {t('lab.apply')}
          </Button>
        ) : null
      }
    >
      <div data-testid="lab-detail" className="grid grid-cols-[minmax(0,5fr)_minmax(0,7fr)] rounded-lg border border-line bg-panel">
        <div className="border-r border-line py-2">
          <div className="flex items-center gap-1 px-3 pb-1 text-meta text-ink2">
            <span className="min-w-0 flex-1">{t('lab.cases')}</span>
            {ROUNDS.map((n) => (
              <span key={n} className="w-10 text-center">{t('lab.turn', { n: n + 1 })}</span>
            ))}
          </div>
          {b.cases.map((c) => (
            <div key={c.id} className="flex items-center gap-1 px-3 py-0.5">
              <span className="min-w-0 flex-1 truncate text-sub text-ink">{c.title}</span>
              {ROUNDS.map((turn) => {
                const r = runOf(cell, c.id, turn)
                if (!r) return <span key={turn} className="w-10" />
                return (
                  <button
                    key={turn}
                    type="button"
                    aria-pressed={r === run}
                    aria-label={r.score === null ? t('lab.run_label_failed', { title: c.title, n: turn + 1 }) : t('lab.run_label', { title: c.title, n: turn + 1, score: r.score })}
                    onClick={() => setAt({ case: c.id, turn })}
                    className={cn('h-7 w-10 cursor-default rounded-sm text-sub text-ink tabular-nums hover:bg-hover', r === run && 'bg-selected font-semibold', r.score === null && 'text-danger')}
                  >
                    {r.score ?? DASH}
                  </button>
                )
              })}
            </div>
          ))}
        </div>
        <AnswerPane key={`${picked.id} ${run.turn} ${run.score}`} id={b.id} candidate={cell.candidate} model={cell.model} case={picked.id} turn={run.turn} />
      </div>
    </Section>
  )
}

function AnswerPane(at: { id: string; candidate: string; model: string; case: string; turn: number }) {
  const t = useT()
  const q = useLatest('lab.answer', at)
  const a = q.data
  if (q.error && !a)
    return (
      <div className="px-4 py-3">
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      </div>
    )
  if (!a)
    return (
      <div className="px-4 py-3">
        <SkeletonList rows={3} />
      </div>
    )
  return (
    <div className="flex min-w-0 flex-col gap-3 px-4 py-3" data-testid="lab-answer">
      <div>
        <h4 className="text-meta text-ink2">{a.score === null ? t('lab.no_score') : t('lab.reason', { score: a.score })}</h4>
        <p className="mt-0.5 text-sub text-ink">{a.error ?? a.reason}</p>
      </div>
      {a.output ? (
        <div className="min-w-0">
          <h4 className="text-meta text-ink2">{t('lab.output')}</h4>
          <div className="mt-1 max-h-scroll overflow-auto">
            <Markdown compact>{a.output}</Markdown>
          </div>
        </div>
      ) : null}
    </div>
  )
}
