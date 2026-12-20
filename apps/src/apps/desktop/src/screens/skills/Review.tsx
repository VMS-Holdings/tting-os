// 상세의 「만듦새」(규칙 검사 일곱)와 「모델 평가」(누를 때만 판정 모델이 읽는다).
import { Banner, BulletList, Button, Section, Spinner, cn } from '@tting-task-manager/ui'
import { CircleCheck, CircleX } from 'lucide-react'
import * as React from 'react'
import type { HubCheck, HubReview } from '../../api-types'
import { useT } from '../../i18n'
import { modelLabel } from '../../parts/models'
import type { HubReviews } from './actions'
import { checkDetail } from './model'
import { codeText, day, ScorePill } from './parts'

export function QualitySection({ score, checks }: { score: number | null; checks: HubCheck[] }) {
  const t = useT()
  return (
    <Section title={t('skillhub.col_score')} actions={<ScorePill score={score} size="md" />}>
      {checks.length ? (
        <div className="flex flex-col gap-2">
          <p className="text-meta text-ink2">{t('skillhub.quality_passed', { passed: checks.filter((c) => c.ok).length, total: checks.length })}</p>
          <ul data-testid="skill-checks" className="divide-y divide-line rounded-lg border border-line bg-panel">
            {checks.map((c) => (
              <li key={c.id} data-check={c.id} data-ok={c.ok} className="flex items-start gap-2.5 px-3.5 py-2.5">
                <span className={cn('mt-0.5 shrink-0 [&_svg]:size-4', c.ok ? 'text-ok' : 'text-danger')}>
                  {c.ok ? <CircleCheck aria-label={t('skillhub.check_pass')} /> : <CircleX aria-label={t('skillhub.check_fail')} />}
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-baseline gap-x-2">
                    <span className="text-sub text-ink">{t(`skillhub.check_${c.id}`)}</span>
                    <CheckDetail check={c} />
                  </div>
                  {c.ok ? null : <p className="mt-0.5 text-meta text-ink2">{t(`skillhub.check_${c.id}_hint`)}</p>}
                </div>
              </li>
            ))}
          </ul>
        </div>
      ) : (
        <p className="text-sub text-ink2">{t('skillhub.quality_none')}</p>
      )}
    </Section>
  )
}

function CheckDetail({ check }: { check: HubCheck }) {
  const t = useT()
  const d = checkDetail(check)
  if (!d) return null
  if ('text' in d) return <span className="font-mono text-min text-ink2">{d.text}</span>
  return <span className="text-meta text-ink2 tabular-nums">{t(d.unit === 'chars' ? 'skillhub.unit_chars' : 'skillhub.unit_lines', { n: d.n })}</span>
}

export function ReviewSection({ skillKey, name, review, readable, reviews }: { skillKey: string; name: string; review: HubReview | null; readable: boolean; reviews: HubReviews }) {
  const t = useT()
  const running = reviews.running(skillKey)
  const start = () => void reviews.start(skillKey, name)
  React.useEffect(() => reviews.settle(skillKey, name, review), [review?.at])
  const progress = (
    <span data-testid="review-progress" className="flex min-w-0 flex-1 items-center gap-2 text-sub text-ink2">
      <Spinner label={t('skillhub.review_running_label')} className="shrink-0" />
      {t('skillhub.review_running')}
    </span>
  )
  if (!review)
    return (
      <Section title={t('skillhub.review_title')}>
        {readable ? (
          <div data-testid="review-empty" className="flex items-center gap-3 rounded-lg border border-line bg-panel px-4 py-3">
            {running ? progress : <p className="min-w-0 flex-1 text-sub text-ink2">{t('skillhub.review_empty')}</p>}
            <Button variant="primary" disabled={running} onClick={start} data-testid="review-run">
              {t('skillhub.review_run')}
            </Button>
          </div>
        ) : (
          <p className="text-sub text-ink2">{t('skillhub.review_unavailable')}</p>
        )}
      </Section>
    )
  const again = (
    <Button size="sm" disabled={running} onClick={start} data-testid="review-run">
      {t('skillhub.review_again')}
    </Button>
  )
  return (
    <Section title={t('skillhub.review_title')} actions={review.current && readable ? again : null}>
      <div className="flex flex-col gap-2">
        {review.current ? null : (
          <Banner tone="warn" actions={readable ? again : null}>
            {t('skillhub.review_stale')}
          </Banner>
        )}
        {running ? <div className="flex py-1">{progress}</div> : null}
        <div data-testid="review-result" className="flex flex-col gap-3 rounded-lg border border-line bg-panel px-4 py-3">
          <div className="flex items-center gap-2">
            <ScorePill score={review.score} size="md" />
            <span className="text-meta text-ink2">{`${modelLabel(review.model)} · ${day(review.at)}`}</span>
          </div>
          <p className="text-sub text-ink">{codeText(review.summary)}</p>
          <div className="grid grid-cols-2 gap-6">
            <ReviewList title={t('skillhub.review_strengths')} lines={review.strengths} />
            <ReviewList title={t('skillhub.review_improvements')} lines={review.improvements} />
          </div>
        </div>
      </div>
    </Section>
  )
}

function ReviewList({ title, lines }: { title: string; lines: string[] }) {
  if (!lines.length) return null
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <h3 className="text-meta font-medium text-ink2">{title}</h3>
      <BulletList lines={lines.map(codeText)} />
    </div>
  )
}
