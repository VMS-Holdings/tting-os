// 비슷한 할 일 경고: 제목을 멈추면 중복 검사 → 막지 않는 배너. 모호 구간이면 판정 모델 토너먼트(knowledge.judge_duplicate)를 따로 불러 배너를 고친다.
import { Banner, Button } from '@tting-task-manager/ui'
import * as React from 'react'
import { call, withTimeout } from '../api'
import type { DuplicateCheck, DuplicateVerdict, JudgedDuplicate } from '../api-types'
import { type MsgKey, useT } from '../i18n'
import { useDebounced } from '../shell/debounce'
import { go, taskRoute } from '../shell/nav'
import { statusLabel } from './task'

const CHECK_DELAY_MS = 400
const CHECK_TIMEOUT_MS = 1500
const JUDGE_TIMEOUT_MS = 25_000
const MIN_TITLE = 4
const DUP_TITLE: Record<Exclude<DuplicateVerdict, 'new'>, MsgKey> = {
  duplicate: 'today.dup_duplicate',
  follow_up: 'today.dup_follow_up',
  ambiguous: 'today.dup_ambiguous',
  subtask: 'today.dup_subtask',
}

/** `title` 과 비슷한 할 일이 있으면 `banner` 에 경고가 담긴다. 만든 뒤에는 `reset` */
export function useDuplicates(title: string, className?: string): { banner: React.ReactNode; reset: () => void } {
  const t = useT()
  const [dup, setDup] = React.useState<DuplicateCheck | null>(null)
  const [judged, setJudged] = React.useState<{ title: string; r: JudgedDuplicate } | null>(null)
  const [judging, setJudging] = React.useState(false)
  const [ignored, setIgnored] = React.useState<string | null>(null)
  const now = title.trim()

  const settled = useDebounced(now, CHECK_DELAY_MS)
  React.useEffect(() => {
    const q = settled
    if (q.length < MIN_TITLE) {
      setDup(null)
      return
    }
    let live = true
    withTimeout(call('knowledge.check_duplicate', { title: q }), CHECK_TIMEOUT_MS).then(
      (r) => {
        if (!live) return
        setDup(r)
        setJudged(null)
        if (!r.needsLlmJudge || !r.matches.length) return
        // 모호 구간: 판정 모델 토너먼트 (기다리는 동안 배너는 그대로)
        setJudging(true)
        withTimeout(call('knowledge.judge_duplicate', { title: q }), JUDGE_TIMEOUT_MS)
          .then((j) => live && j.judged && setJudged({ title: q, r: j }), () => {})
          .finally(() => live && setJudging(false))
      },
      () => live && setDup(null), // 중복 검사는 막지 않는 경고라 실패하면 배너만 내린다
    )
    return () => {
      live = false
      setJudging(false)
    }
  }, [settled])

  const reset = React.useCallback(() => (setDup(null), setJudged(null), setIgnored(null)), [])

  // 토너먼트 결과가 같은 제목이면 그것으로 배너를 고친다 (new 면 배너를 내린다)
  const j = judged && judged.title === now ? judged.r : null
  const verdict = j ? j.verdict : dup?.verdict
  const matches = j ? (j.champion ? [j.champion, ...j.matches.filter((m) => m.ref !== j.champion!.ref)] : []) : (dup?.matches ?? [])
  const show = dup && verdict && verdict !== 'new' && matches.length > 0 && ignored !== now
  const banner = show ? (
    <Banner
      tone="warn"
      className={className}
      title={t(DUP_TITLE[verdict])}
      actions={
        <Button size="sm" variant="ghost" onClick={() => setIgnored(now)}>
          {t('today.dup_ignore')}
        </Button>
      }
    >
      {judging && !j ? (
        <div className="text-meta text-ink2" data-testid="dup-judging">
          {t('today.dup_judging')}
        </div>
      ) : null}
      {j?.reason ? (
        <div className="text-meta text-ink2" data-testid="dup-judged">
          {t('today.dup_judged', { reason: j.reason })}
        </div>
      ) : null}
      <ul className="mt-1 flex flex-col gap-0.5">
        {matches.map((m) => (
          <li key={m.ref}>
            <button type="button" onClick={() => go(taskRoute(m.ref))} className="cursor-default text-left text-sub text-ink underline decoration-accent underline-offset-4 hover:decoration-2">
              {m.title}
            </button>
            <span className="ml-2 text-meta text-ink2">
              {statusLabel(m.status)} · {Math.round(m.score * 100)}%
            </span>
          </li>
        ))}
      </ul>
    </Banner>
  ) : null
  return { banner, reset }
}
