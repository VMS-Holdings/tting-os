// 상품 상세: 왼쪽 상품 그림, 오른쪽 이름 · 값 · 실행 → 작동 흐름 · 말 거는 예시 → 소개 → 필요한 것. 그림과 글은 tting 이 준 그대로 보인다.
import { AlertDialog, Badge, Banner, Button, Dialog, DialogContent, ErrorLine, ListRow, Markdown, Section, SkeletonList, toast } from '@tting-task-manager/ui'
import { Clock, Coins, Download, MessageCircle } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { AboutStep, MarketDetail as Detail, PendingLogin } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { TtingSignIn } from '../../parts/login-wait'
import { BackTo, Flow, Gallery, StoreSection } from '../../parts/store'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { useSetter } from '../settings/useSettings'
import { Price, SkuBadges, SkuCover, SkuIcon } from './sku'

const SCOPES = ['market', 'tting', 'accounts', 'settings']
/** 넣는 것을 이만큼만 이름으로 적고 나머지는 개수로 적는다 */
const INPUTS = 4

export function MarketDetail({ skuId, active, login }: { skuId: string; active: boolean; login: PendingLogin | null | undefined }) {
  const t = useT()
  const d = useLatest('market.detail', { sku_id: skuId }, { active, scopes: SCOPES })
  const back = <BackTo label={t('market.back')} onClick={() => go({ screen: 'market' })} />
  if (d.error)
    return (
      <div className="px-screen-x py-4">
        {back}
        <ErrorLine onRetry={d.reload} retryLabel={t('common.retry')}>
          {d.error}
        </ErrorLine>
      </div>
    )
  if (!d.data) return <SkeletonList rows={6} className="px-screen-x py-4" />
  const s = d.data.sku
  const images = s.images ?? []
  return (
    <div className="mx-auto flex w-full max-w-page-wide flex-col gap-6 px-screen-x pt-4 pb-16">
      {back}
      {d.data.offline ? <Banner tone="warn">{t('market.offline')}</Banner> : null}
      <div className="grid grid-cols-1 items-start gap-8 md:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        {images.length ? (
          <Gallery key={skuId} items={images.map((url) => ({ picture: { url } }))} label={t('market.images')} ratio="aspect-[3/2]" tall={s.detailImageRatio === '4:6'} />
        ) : (
          <div className="aspect-[3/2] overflow-hidden rounded-xl border border-line bg-muted">
            <SkuCover c={s} />
          </div>
        )}
        <Buy x={d.data} login={login} onChanged={d.reload} />
      </div>
      <About x={d.data} />
    </div>
  )
}

function Buy({ x, login, onChanged }: { x: Detail; login: PendingLogin | null | undefined; onChanged: () => void }) {
  const t = useT()
  const s = x.sku
  const turning = useSetter()
  const [confirm, setConfirm] = React.useState(false)
  const [choices, setChoices] = React.useState<{ workflow_id: string; name: string }[] | null>(null)
  const [busy, setBusy] = React.useState(false)
  const points = s.runEstimate?.blockingPoints ?? null
  const seconds = s.runEstimate?.medianDurationSeconds ?? null

  const run = async (workflow_id?: string) => {
    setBusy(true)
    const r = await act('market.run', { sku_id: s.skuId, confirm: true, ...(workflow_id ? { workflow_id } : {}) })
    setBusy(false)
    if (!r) return
    if (r.kind === 'started') toast(t('market.run_started'), { level: 'ok', onClick: () => go({ screen: 'market', tab: 'mine' }) })
    else if (r.kind === 'choose') setChoices(r.choices)
    else {
      toast(t('market.not_owned'), { level: 'warn' })
      void openUrl(r.web_url)
    }
  }

  const runnable = x.signed_in && x.cloud_runnable
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="flex items-start gap-3">
        <SkuIcon c={s} className="size-14 rounded-xl text-title" />
        <div className="min-w-0 flex-1">
          <h2 className="text-title font-semibold text-ink">{s.name}</h2>
          <p className="mt-0.5 text-sub text-ink2">{s.publisher.displayName ?? ''}</p>
        </div>
      </div>
      <SkuBadges c={s} />
      {s.summary ? <p className="text-body text-ink">{s.summary}</p> : null}
      <Price c={s} large />
      <div className="flex flex-col gap-2 [&>button]:w-full">
        {!x.signed_in ? <TtingSignIn login={login} variant="primary" /> : null}
        {runnable ? (
          <Button variant="primary" disabled={x.offline || !x.cloud_runs || busy} onClick={() => setConfirm(true)}>
            {t(`market.run_${x.run_kind}`)}
          </Button>
        ) : null}
        <Button variant={x.signed_in && !runnable ? 'primary' : 'secondary'} onClick={() => void openUrl(x.web_url)}>
          {t('market.open_in_tting')}
        </Button>
      </div>
      {runnable && !x.cloud_runs ? (
        <p className="flex flex-wrap items-center gap-2 text-meta text-ink2">
          {t('market.cloud_runs_off')}
          <Button size="sm" disabled={turning.busy} onClick={() => void turning.set('tting.cloud_runs', true).then((r) => r && onChanged())} data-testid="cloud-runs-on">
            {t('market.cloud_runs_turn_on')}
          </Button>
        </p>
      ) : null}
      <ul className="flex flex-col gap-2 border-t border-line pt-4 text-sub text-ink2 tabular-nums [&_li]:flex [&_li]:items-center [&_li]:gap-2 [&_svg]:size-4">
        <li>
          <Download aria-hidden />
          {t('market.installs', { n: s.installCount })}
        </li>
        {seconds ? (
          <li>
            <Clock aria-hidden />
            {t('market.time', { time: seconds < 60 ? t('market.seconds', { n: seconds }) : t('market.minutes', { n: Math.round(seconds / 60) }) })}
          </li>
        ) : null}
        {points ? (
          <li>
            <Coins aria-hidden />
            {t('market.cost', { points })}
          </li>
        ) : null}
      </ul>
      <AlertDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={t('market.confirm_title', { name: s.name })}
        description={points === null ? t('market.confirm_body') : t('market.confirm_body_points', { points })}
        confirmLabel={t('market.confirm_run')}
        cancelLabel={t('common.cancel')}
        onConfirm={() => void run()}
      />
      {choices ? (
        <Dialog open onOpenChange={(o) => !o && setChoices(null)}>
          <DialogContent title={t('market.choose_title')} description={t('market.choose_body')} closeLabel={t('common.close')} width="sm">
            <div className="flex flex-col">
              {choices.map((c) => (
                <ListRow
                  key={c.workflow_id}
                  title={c.name}
                  subtitle={c.workflow_id}
                  onClick={() => {
                    setChoices(null)
                    void run(c.workflow_id)
                  }}
                />
              ))}
            </div>
          </DialogContent>
        </Dialog>
      ) : null}
    </div>
  )
}

function About({ x }: { x: Detail }) {
  const t = useT()
  const s = x.sku
  const [open, setOpen] = React.useState(false)
  const inputs: AboutStep[] = (s.variables ?? []).slice(0, INPUTS).map((v) => ({ title: v.name.replaceAll('_', ' ') }))
  const more = (s.variables?.length ?? 0) - inputs.length
  if (more > 0) inputs.push({ title: t('market.vars_more', { n: more }) })
  const work: AboutStep[] = (s.tasks ?? []).map((k) => ({ title: k.name, ai: k.kind === 'AGENT', body: k.kind === 'NOTIFY' ? t('market.task_notify') : undefined }))
  return (
    <div className="mt-6 flex flex-col gap-12">
      {work.length ? (
        <StoreSection title={t('market.sect_flow')}>
          <Flow from={inputs} work={work} gives={t('market.flow_in')} where={t('market.flow_where')} />
        </StoreSection>
      ) : null}
      {s.conversationStarters?.length ? (
        <StoreSection title={t('market.sect_talk')}>
          <ul className="grid grid-cols-1 gap-2 md:grid-cols-2">
            {s.conversationStarters.map((q) => (
              <li key={q} className="flex items-start gap-2.5 rounded-xl border border-line bg-panel px-4 py-3 text-body text-ink [&>svg]:mt-1 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-ink2">
                <MessageCircle aria-hidden />
                {q}
              </li>
            ))}
          </ul>
        </StoreSection>
      ) : null}
      {s.feedbackChips?.length ? (
        <StoreSection title={t('market.sect_liked')}>
          <div className="flex flex-wrap gap-2">
            {s.feedbackChips.map((c) => (
              <Badge key={c.key} size="md" tone="outline">
                {c.name}
                <b className="font-semibold text-ink tabular-nums">{c.count}</b>
              </Badge>
            ))}
          </div>
        </StoreSection>
      ) : null}
      {s.description ? (
        <StoreSection title={t('market.sect_about')}>
          <div className="max-w-page-read">
            <Markdown onLink={(h) => void openUrl(h)}>{s.description}</Markdown>
          </div>
        </StoreSection>
      ) : null}
      {x.requirements.length ? (
        <Section title={t('market.requirements')} count={x.requirements.length} open={open} onToggle={() => setOpen(!open)}>
          {x.requirements.map((r, i) => (
            <ListRow
              key={i}
              title={r.nameHint}
              subtitle={r.description ?? undefined}
              meta={
                <>
                  <Badge tone="neutral">{tKey(`market.req.${r.refKind}`)}</Badge>
                  {r.required ? null : <Badge tone="outline">{t('market.optional')}</Badge>}
                </>
              }
            />
          ))}
        </Section>
      ) : null}
    </div>
  )
}
