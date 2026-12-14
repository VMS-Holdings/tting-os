// 오른쪽 검사 칸: 메타 · 근거 · 한 칸 이웃
import { Badge, ErrorLine, KeyValue, KindDot, ListRow, Section, SidePanel, SkeletonList } from '@tting-os/ui'
import { ExternalLink } from 'lucide-react'
import { openUrl } from '../../api'
import { ago, type MsgKey, shortDate, useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import type { CommunityInfo } from './communities'

const isIso = (v: unknown): v is string => typeof v === 'string' && /^\d{4}-\d{2}-\d{2}T/.test(v)

export function Inspector({
  nodeKey,
  active,
  community,
  onClose,
  onPick,
}: {
  nodeKey: string
  active: boolean
  /** 이 노드가 속한 GraphRAG 커뮤니티 (요약) */
  community?: CommunityInfo | null
  onClose: () => void
  onPick: (k: string) => void
}) {
  const t = useT()
  const q = useLatest('knowledge.node', { key: nodeKey }, { active })
  const d = q.data && q.data.node.key === nodeKey ? q.data : undefined
  const typeLabel = (ty: string) => t(`graph.type_${ty}` as MsgKey)
  const own = typeof d?.meta.community === 'object' ? d.meta.community : null
  const metaRows = d ? Object.entries(d.meta).filter(([k]) => k !== 'community') : []
  return (
    <SidePanel
      className="h-full"
      title={d?.node.title ?? nodeKey}
      subtitle={d ? `${typeLabel(d.node.type)} · ${String(d.meta.topic ?? d.node.cluster ?? '')}` : undefined}
      leading={d ? <KindDot type={d.node.type} /> : undefined}
      onClose={onClose}
      closeLabel={t('graph.close_inspector')}
    >
      {q.error && !d ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
      ) : !d ? (
        <SkeletonList rows={5} />
      ) : (
        <div className="flex flex-col gap-4" data-testid="inspector">
          {d.node.body ? <p className="text-sub text-ink">{d.node.body}</p> : null}
          <div className="flex flex-wrap gap-1.5">
            {d.node.tier ? <Badge tone="outline">{d.node.tier}</Badge> : null}
            {d.node.status ? <Badge tone={d.node.status === 'confirmed' ? 'neutral' : 'warn'}>{d.node.status}</Badge> : null}
          </div>
          {own ? (
            <Section title={t('graph.community_summary')}>
              <p className="text-meta text-ink2">{t('graph.community_members', { n: own.size ?? own.members?.length ?? 0 })}</p>
            </Section>
          ) : community && community.key !== nodeKey ? (
            <Section title={t('graph.community_of')} bodyClassName="flex flex-col">
              <ListRow
                className="min-h-9 py-1.5"
                title={community.label}
                subtitle={community.summary ?? undefined}
                meta={<span className="text-meta tabular-nums">{community.size}</span>}
                onClick={() => onPick(community.key)}
              />
            </Section>
          ) : null}
          <Section title={t('graph.meta')}>
            <div className="rounded-lg border border-line bg-bg px-3 py-2.5">
              <KeyValue
                className="text-meta"
                rows={metaRows.map(([k, v]) => ({
                  k: <span className="font-mono">{k}</span>,
                  v: isIso(v) ? `${shortDate(v)} · ${ago(v)}` : typeof v === 'number' ? <span className="font-mono">{v}</span> : String(v ?? '—'),
                }))}
              />
            </div>
          </Section>
          <Section title={t('graph.sources')} count={d.sources.length} bodyClassName="flex flex-col">
            {d.sources.length === 0 ? (
              <p className="text-meta text-ink2">—</p>
            ) : (
              d.sources.map((s, i) => (
                <ListRow
                  key={i}
                  className="min-h-9 py-1.5"
                  leading={<ExternalLink className="size-3.5 text-ink2" />}
                  title={s.title}
                  subtitle={s.kind}
                  onClick={s.url ? () => void openUrl(s.url!) : undefined}
                  interactive={!!s.url}
                />
              ))
            )}
          </Section>
          <Section title={t('graph.neighbors')} count={d.neighbors.length} bodyClassName="flex flex-col">
            {d.neighbors.length === 0 ? (
              <p className="text-meta text-ink2">{t('graph.no_neighbors')}</p>
            ) : (
              d.neighbors.map((n) => (
                <ListRow
                  key={`${n.key}-${n.rel}`}
                  className="min-h-9 py-1.5"
                  leading={<KindDot type={n.type} />}
                  title={n.title}
                  meta={n.rel ? <span className="font-mono text-min">{n.rel}</span> : undefined}
                  onClick={() => onPick(n.key)}
                />
              ))
            )}
          </Section>
        </div>
      )}
    </SidePanel>
  )
}
