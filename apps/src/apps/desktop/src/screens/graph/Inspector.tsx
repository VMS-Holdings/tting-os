// 오른쪽 검사 칸: 지금 맞는 것 · 바뀐 것 · 만든 작업 · 근거 · 사람 · 한 칸 이웃 · 메타
import { Badge, Dot, ErrorLine, KeyValue, KindDot, LabeledBox, ListRow, Section, SidePanel, SkeletonList, Timeline } from '@tting-task-manager/ui'
import { ExternalLink } from 'lucide-react'
import { openUrl } from '../../api'
import type { KnowledgeWork } from '../../api-types'
import { ago, shortDate, tKey, useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { prLabel } from '../rooms/prs'
import type { CommunityInfo } from './communities'
import { changeDetail, metaRows, workTone } from './detail'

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
  const q = useLatest('knowledge.node', { key: nodeKey }, { active, scopes: ['knowledge'] })
  const d = q.data && q.data.node.key === nodeKey ? q.data : undefined
  const typeLabel = (ty: string) => tKey(`graph.type_${ty}`)
  const own = typeof d?.meta.community === 'object' ? d.meta.community : null
  const workLabel = (w: KnowledgeWork) => (w.kind === 'run' ? t('chat.run_label', { n: w.letter ?? '' }).trim() : (w.task ?? ''))
  const workState = (w: KnowledgeWork) => {
    const state = !w.state ? null : w.kind === 'task' ? tKey(`common.status_${w.state}`) : w.state === 'waiting' ? t('chat.group_check') : tKey(`chat.run_${w.state}`)
    return [state, w.pr ? prLabel(w.pr) : null].filter(Boolean).join(' · ')
  }
  return (
    <SidePanel
      className="h-full"
      title={d?.node.title ?? nodeKey}
      subtitle={d ? [typeLabel(d.node.type), d.node.topic].filter(Boolean).join(' · ') : undefined}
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
          {d.node.now ? (
            <LabeledBox label={t('graph.now')} data-testid="knowledge-now">
              <p className="text-sub whitespace-pre-line text-ink">{d.node.now}</p>
            </LabeledBox>
          ) : null}
          <div className="flex flex-wrap gap-1.5">
            <Badge tone={d.node.truth === 'confirmed' ? 'neutral' : 'warn'}>{d.node.truth === 'confirmed' ? t('graph.confirmed') : t('graph.deprecated')}</Badge>
            <Badge tone="outline">{t('graph.sources_n', { n: d.sources.length })}</Badge>
            {d.node.updated_at ? <Badge tone="outline">{t('graph.updated_on', { date: shortDate(d.node.updated_at) })}</Badge> : null}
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
          {d.changes.length ? (
            <Section title={t('graph.changes')} count={d.changes.length}>
              <Timeline
                data-testid="knowledge-changes"
                items={d.changes.map((c, i) => ({ key: `${c.at}-${i}`, time: shortDate(c.at), title: c.what, detail: changeDetail(c, d.works, workLabel) || undefined }))}
              />
            </Section>
          ) : null}
          {d.works.length ? (
            <Section title={t('graph.works')} count={d.works.length} bodyClassName="flex flex-col">
              {d.works.map((w) => (
                <ListRow
                  key={`${w.kind}-${w.run ?? w.task}`}
                  data-testid="knowledge-work"
                  className="min-h-9 py-1.5"
                  leading={<Dot tone={workTone(w)} />}
                  title={`${workLabel(w)}${w.kind === 'run' ? ' · ' : ' '}${w.title}`}
                  subtitle={workState(w) || undefined}
                  meta={<span className="font-mono text-min">{w.kind}</span>}
                  onClick={w.task ? () => go({ screen: 'rooms', task: w.task!, ...(w.run ? { run: w.run } : {}) }) : undefined}
                  interactive={!!w.task}
                />
              ))}
            </Section>
          ) : null}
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
                  subtitle={s.kind ?? undefined}
                  onClick={s.url ? () => void openUrl(s.url!) : undefined}
                  interactive={!!s.url}
                />
              ))
            )}
          </Section>
          {d.people.length ? (
            <Section title={t('graph.people')} count={d.people.length} bodyClassName="flex flex-col">
              {d.people.map((p) => (
                <ListRow
                  key={`${p.handle}-${p.role}`}
                  className="min-h-9 py-1.5"
                  leading={<KindDot type="person" />}
                  title={p.name}
                  meta={<span className="text-min">{p.role === 'decided' ? t('graph.person_decided') : t('graph.person_requested')}</span>}
                  interactive={false}
                />
              ))}
            </Section>
          ) : null}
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
          <Section title={t('graph.meta')}>
            <div className="rounded-lg border border-line bg-bg px-3 py-2.5">
              <KeyValue
                className="text-meta"
                rows={metaRows(d.meta).map(([k, v]) => ({
                  k: <span className="font-mono">{k}</span>,
                  v: isIso(v) ? `${shortDate(v)} · ${ago(v)}` : typeof v === 'number' ? <span className="font-mono">{v}</span> : String(v ?? '—'),
                }))}
              />
            </div>
          </Section>
        </div>
      )}
    </SidePanel>
  )
}
