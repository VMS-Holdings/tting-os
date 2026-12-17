// 설정 → 연결의 「CLI 에 연결된 MCP」: CLI 마다 한 줄이고, 펼치면 그 CLI 의 서버가 나온다. 보기만 한다.
import { Badge, EmptyState, ErrorLine, ProviderMark, SkeletonList } from '@tting-os/ui'
import { Cable } from 'lucide-react'
import type { HubMcp } from '../../api-types'
import { useT } from '../../i18n'
import { AGENT_NAMES, AGENTS } from '../../parts/agents'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { useFolding } from '../skills/collapsed'
import { TransportBadge } from '../skills/McpRows'
import { hubRoute, mcpTitle, scopeLabel, serverKey } from '../skills/model'
import { count, GroupHead, HubRow, PlaceBadge } from '../skills/parts'
import { SettingsBlock, SettingsSection } from './parts'

/** 켜진 것부터, 이름순 */
const inOrder = (list: HubMcp[]) => [...list].sort((a, b) => Number(b.enabled) - Number(a.enabled) || mcpTitle(a).localeCompare(mcpTitle(b)))

export function CliMcpSection() {
  const t = useT()
  const q = useLatest('skillhub.overview', {}, { scopes: ['skillhub'] })
  const { closed, toggle } = useFolding('connections.cli.closed', AGENTS)
  // 설정에 없고 사용 기록에만 남은 서버는 연결된 것이 아니다
  const servers = (q.data?.mcp ?? []).filter((m) => m.scope !== 'unknown')
  const groups = AGENTS.map((agent) => ({ agent, items: inOrder(servers.filter((m) => m.provider === agent)) })).filter((g) => g.items.length > 0)
  return (
    <SettingsSection title={t('settings.connections.cli')} description={t('settings.connections.cli_hint')}>
      {q.error && !q.data ? (
        <SettingsBlock>
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {q.error}
          </ErrorLine>
        </SettingsBlock>
      ) : !q.data ? (
        <SettingsBlock>
          <SkeletonList rows={2} />
        </SettingsBlock>
      ) : groups.length === 0 ? (
        <SettingsBlock>
          <EmptyState icon={<Cable />} title={t('settings.connections.cli_none')} />
        </SettingsBlock>
      ) : null}
      {groups.map(({ agent, items }) => {
        const open = !closed.has(agent)
        return (
          <div key={agent} data-cli-mcp={agent}>
            <div className="px-3 py-2">
              <GroupHead open={open} onToggle={() => toggle(agent)} counts={count(items.length)}>
                <ProviderMark provider={agent} name={AGENT_NAMES[agent]} className="size-4" />
                <span className="shrink-0 text-body text-ink">{AGENT_NAMES[agent]}</span>
                {open ? null : <span className="min-w-0 truncate text-meta text-ink2">{items.map(mcpTitle).join(' · ')}</span>}
              </GroupHead>
            </div>
            {open ? (
              <div className="divide-y divide-line border-t border-line">
                {items.map((m) => (
                  <HubRow key={m.key} data-mcp={m.key} dim={!m.enabled} className="gap-2 pl-10 first:rounded-t-none" onOpen={() => go(hubRoute('skills', serverKey(m.key)))}>
                    <span className="min-w-0 truncate text-sub text-ink">{mcpTitle(m)}</span>
                    <TransportBadge transport={m.transport} />
                    {m.target ? <span className="min-w-0 truncate font-mono text-min text-ink2">{m.target}</span> : null}
                    <span className="ml-auto flex shrink-0 items-center gap-1.5">
                      {m.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
                      <PlaceBadge label={scopeLabel(m.scope, m.origin)} />
                    </span>
                  </HubRow>
                ))}
              </div>
            ) : null}
          </div>
        )
      })}
    </SettingsSection>
  )
}
