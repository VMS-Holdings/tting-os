// MCP 서버 상세: 머리 · 숫자 칸 · 30일 막대 · 시간별 표 · 토큰 내역 · 도구별 호출 수.
import * as React from 'react'
import { Badge, ErrorLine, KeyValue, Section, SkeletonList } from '@tting-task-manager/ui'
import type { HubMcpDetail } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { useLatest } from '../../shell/data'
import { approxTokens, formatTokens } from './format'
import { McpActions, McpStatusBadge, useMcpOutcomes } from './McpAuth'
import { TransportBadge } from './McpRows'
import { type HubTab, mcpTitle, type ProviderMap, readsOf, scopeLabel, totalCalls } from './model'
import { count, DASH, day, DayBars, DetailFrame, PlaceBadge, StatTile, StatTiles, TokenSplit, UnreadBanner } from './parts'
import { HourSection } from './UsageGrid'

export function McpDetail({ mcpKey, tab, providers, active }: { mcpKey: string; tab: HubTab; providers: ProviderMap; active: boolean }) {
  const t = useT()
  const q = useLatest('skillhub.mcp', { key: mcpKey }, { active, scopes: ['skillhub'] })
  return (
    <DetailFrame tab={tab}>
      {q.error && !q.data ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : q.data ? (
        <Loaded d={q.data} providers={providers} active={active} />
      ) : (
        <SkeletonList rows={6} />
      )}
    </DetailFrame>
  )
}

function Loaded({ d, providers, active }: { d: HubMcpDetail; providers: ProviderMap; active: boolean }) {
  const t = useT()
  const m = d.mcp
  const agent = providers[m.provider]
  const rows = React.useMemo(() => [m], [m])
  useMcpOutcomes(rows)
  const result = <StatTile label={t('skillhub.result_short')} value={approxTokens(m.result_tokens)} sub={t('skillhub.stat_result_hint')} />
  return (
    <>
      <div>
        <div className="flex flex-wrap items-center gap-1.5">
          <h2 className="mr-1 text-title font-semibold text-ink">{mcpTitle(m)}</h2>
          <AgentMark agent={m.provider} />
          <TransportBadge transport={m.transport} />
          <PlaceBadge label={scopeLabel(m.scope, m.origin)} />
          {m.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
          <McpStatusBadge m={m} />
          <span className="ml-auto">
            <McpActions m={m} />
          </span>
        </div>
        {m.issue ? (
          <p className="mt-1 text-sub text-ink2" data-mcp-issue>
            {m.issue}
          </p>
        ) : null}
      </div>

      <KeyValue
        rows={[
          { k: t('skillhub.mcp_name'), v: <span className="font-mono text-meta">{m.name}</span> },
          { k: t('skillhub.mcp_target'), v: m.target ? <span className="font-mono text-meta">{m.target}</span> : DASH },
        ]}
      />

      {!readsOf(m, providers) ? (
        <UnreadBanner agent={m.provider} />
      ) : (
        <>
          <StatTiles>
            <StatTile label={t('skillhub.stat_30d')} value={t('skillhub.calls', { n: m.usage.calls_30d })} />
            <StatTile label={t('skillhub.stat_total')} value={t('skillhub.calls', { n: totalCalls(m.usage) })} />
            <StatTile label={t('skillhub.stat_last')} value={m.usage.last_used ? day(m.usage.last_used) : t('skillhub.never_used')} />
            <StatTile
              label={t('skillhub.stat_spent')}
              value={agent.token_usage ? formatTokens(m.usage.tokens) : DASH}
              sub={agent.token_usage ? t('skillhub.stat_cache_read', { n: formatTokens(m.usage.cache_read) }) : t('skillhub.no_token_usage')}
            />
            {result}
          </StatTiles>
          <Section title={t('skillhub.chart_title')}>
            <DayBars days={d.days} tokens={agent.token_usage} />
          </Section>
          <HourSection keys={[m.key]} active={active} />
          {agent.token_usage ? (
            <Section title={t('skillhub.tokens_title')}>
              <TokenSplit tokens={d.tokens} />
            </Section>
          ) : null}
        </>
      )}

      <Section title={t('skillhub.mcp_tools')} count={d.tools.length}>
        {d.tools.length ? (
          <div className="overflow-hidden rounded-lg border border-line bg-panel">
            <table data-testid="mcp-tools" className="w-full text-sub">
              <thead>
                <tr className="text-left text-meta text-ink2">
                  <th scope="col" className="px-3.5 py-2 font-medium">
                    {t('skillhub.mcp_tools')}
                  </th>
                  <th scope="col" className="w-28 px-3.5 py-2 text-right font-medium">
                    {t('skillhub.mcp_calls')}
                  </th>
                  <th scope="col" className="w-32 px-3.5 py-2 text-right font-medium">
                    {t('skillhub.stat_last')}
                  </th>
                </tr>
              </thead>
              <tbody>
                {d.tools.map((tool) => (
                  <tr key={tool.name} data-tool={tool.name} className="border-t border-line">
                    <td className="px-3.5 py-2 font-mono text-meta text-ink">{tool.name}</td>
                    <td className="px-3.5 py-2 text-right text-ink tabular-nums">{count(tool.calls)}</td>
                    <td className="px-3.5 py-2 text-right text-ink2 tabular-nums">{tool.last_used ? day(tool.last_used) : DASH}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <p className="text-sub text-ink2">{t('skillhub.mcp_tools_empty')}</p>
        )}
      </Section>
    </>
  )
}
