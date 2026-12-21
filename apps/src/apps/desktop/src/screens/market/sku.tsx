// 상품 하나를 보이는 조각: 표지 · 아이콘 · 값 · 목록 칸
import { Avatar, Badge, cn } from '@tting-task-manager/ui'
import { Bot, Download, Sparkles, Workflow } from 'lucide-react'
import type { SkuCard, SkuKind } from '../../api-types'
import { getLang, useT } from '../../i18n'
import { CoverCard, StorePicture } from '../../parts/store'
import { go } from '../../shell/nav'

const KIND_ICON: Record<SkuKind, typeof Bot> = { AGENT: Bot, SKILL: Sparkles, WORKFLOW: Workflow }

const money = (minor: number) => new Intl.NumberFormat(getLang(), { style: 'currency', currency: 'USD' }).format(minor / 100)

/** 지금 값과, 할인 중이면 원래 값 */
export function Price({ c, large }: { c: SkuCard; large?: boolean }) {
  const t = useT()
  const now = c.promotion ? c.promotion.priceMinor : c.priceMinor
  return (
    <span className={cn('inline-flex flex-wrap items-baseline gap-x-1.5 tabular-nums', large ? 'text-title' : 'text-sub')}>
      <b className="font-semibold text-ink">{now === null ? t('market.free') : money(now)}</b>
      {c.promotion && c.priceMinor !== null ? (
        <>
          <s className={cn('text-ink2', large ? 'text-body' : 'text-meta')}>{money(c.priceMinor)}</s>
          {c.promotion.percent < 100 ? <span className={cn('font-medium text-danger', large ? 'text-body' : 'text-meta')}>{t('market.off', { n: c.promotion.percent })}</span> : null}
        </>
      ) : null}
    </span>
  )
}

export function SkuIcon({ c, className }: { c: SkuCard; className?: string }) {
  if (!c.iconUrl) return <Avatar name={c.name} className={cn('rounded-md', className)} />
  return <img src={c.iconUrl} alt="" loading="lazy" className={cn('size-7 shrink-0 rounded-md border border-line bg-muted object-cover', className)} />
}

/** 표지가 없는 상품은 종류 그림과 이름으로 채운다 */
export function SkuCover({ c }: { c: SkuCard }) {
  const Icon = KIND_ICON[c.skuKind]
  const plain = (
    <div className="flex size-full flex-col justify-between p-5 text-ink">
      <Icon className="size-7" strokeWidth={1.5} />
      <span className="line-clamp-3 text-title font-semibold text-balance">{c.name}</span>
    </div>
  )
  return c.coverImageUrl ? <StorePicture of={{ url: c.coverImageUrl }} fallback={plain} /> : plain
}

export function SkuTile({ c, large }: { c: SkuCard; large?: boolean }) {
  const t = useT()
  return (
    <CoverCard ratio="aspect-[3/2]" cover={<SkuCover c={c} />} data-sku={c.skuId} onOpen={() => go({ screen: 'market', key: c.skuId })}>
      <div className={cn('flex flex-1 flex-col gap-2', large ? 'p-4' : 'p-3')}>
        <div className="flex items-start gap-2.5">
          <SkuIcon c={c} className="mt-0.5" />
          <div className="min-w-0 flex-1">
            <div className={cn('line-clamp-2 font-semibold text-ink', large ? 'text-heading' : 'text-body')}>{c.name}</div>
            <div className="truncate text-meta text-ink2">{c.publisher.displayName ?? ''}</div>
          </div>
        </div>
        {large && c.summary ? <p className="line-clamp-2 text-sub text-ink2">{c.summary}</p> : null}
        <div className="mt-auto flex items-center gap-2">
          <Price c={c} />
          <span className="ml-auto inline-flex items-center gap-1 text-meta text-ink2 tabular-nums [&_svg]:size-3.5">
            <Download aria-hidden />
            <span className="sr-only">{t('market.installs', { n: c.installCount })}</span>
            <span aria-hidden>{c.installCount}</span>
          </span>
        </div>
      </div>
    </CoverCard>
  )
}

export function SkuBadges({ c }: { c: SkuCard }) {
  const t = useT()
  return (
    <div className="flex flex-wrap items-center gap-1">
      <Badge tone="neutral">{t(`market.kind.${c.skuKind}`)}</Badge>
      {c.publisher.official ? <Badge tone="neutral">{t('market.badge.official')}</Badge> : null}
      {c.saleMode === 'RUN_PACK' ? <Badge tone="outline">{t('market.badge.once')}</Badge> : null}
      {c.machineTranslated ? <Badge tone="outline">{t('market.badge.translated')}</Badge> : null}
    </div>
  )
}
