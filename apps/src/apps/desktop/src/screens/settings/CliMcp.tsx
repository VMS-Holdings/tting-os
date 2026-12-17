// 설정 → 연결의 「CLI 에 연결된 MCP」: CLI 마다 한 줄이고, 펼치면 그 CLI 의 서버가 나온다. 플러그인의 서버는 플러그인별로 접어 둔다. 보기만 한다.
import { Badge, EmptyState, ErrorLine, ProviderMark, SkeletonList } from '@tting-os/ui'
import { Cable } from 'lucide-react'
import type { HubMcp } from '../../api-types'
import { useT } from '../../i18n'
import { AGENT_NAMES, AGENTS } from '../../parts/agents'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { useFolding } from '../skills/collapsed'
import { LoginBadge, TransportBadge } from '../skills/McpRows'
import { attachedMcp, hubRoute, mcpTitle, scopeLabel, serverKey } from '../skills/model'
import { count, GroupHead, HubRow, PlaceBadge } from '../skills/parts'
import { SettingsBlock, SettingsSection } from './parts'

export function CliMcpSection() {
  const t = useT()
  const q = useLatest('skillhub.overview', {}, { scopes: ['skillhub'] })
  const { closed, toggle } = useFolding('connections.cli.closed', AGENTS)
  const { closed: opened, toggle: togglePlugin } = useFolding('connections.cli.plugins', [])
  const groups = AGENTS.map((agent) => ({ agent, ...attachedMcp(q.data?.mcp ?? [], agent) })).filter((g) => g.total > 0)
  const counts = (items: HubMcp[]) => {
    const locked = items.filter((m) => m.needs_login).length
    return locked > 0 ? `${count(items.length)} · ${t('skillhub.needs_login')} ${count(locked)}` : count(items.length)
  }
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
      {groups.map(({ agent, own, plugins }) => {
        const open = !closed.has(agent)
        const all = [...own, ...plugins.flatMap((p) => p.items)]
        return (
          <div key={agent} data-cli-mcp={agent}>
            <div className="px-3 py-2">
              <GroupHead open={open} onToggle={() => toggle(agent)} counts={counts(all)}>
                <ProviderMark provider={agent} name={AGENT_NAMES[agent]} className="size-4" />
                <span className="shrink-0 text-body text-ink">{AGENT_NAMES[agent]}</span>
                {open ? null : <span className="min-w-0 truncate text-meta text-ink2">{all.map(mcpTitle).join(' · ')}</span>}
              </GroupHead>
            </div>
            {open ? (
              <div className="divide-y divide-line border-t border-line">
                {own.map((m) => (
                  <ServerRow key={m.key} m={m} className="pl-10" />
                ))}
                {plugins.map(({ name, items }) => {
                  const id = `${agent}:${name}`
                  const shown = opened.has(id)
                  return (
                    <div key={id} data-cli-plugin={name}>
                      <div className="py-1 pr-3 pl-9">
                        <GroupHead open={shown} onToggle={() => togglePlugin(id)} counts={counts(items)}>
                          <span className="shrink-0 text-sub text-ink">{t('skillhub.source_plugin_named', { name })}</span>
                          {shown ? null : <span className="min-w-0 truncate text-meta text-ink2">{items.map(mcpTitle).join(' · ')}</span>}
                        </GroupHead>
                      </div>
                      {shown ? (
                        <div className="divide-y divide-line border-t border-line">
                          {items.map((m) => (
                            <ServerRow key={m.key} m={m} className="pl-16" />
                          ))}
                        </div>
                      ) : null}
                    </div>
                  )
                })}
              </div>
            ) : null}
          </div>
        )
      })}
    </SettingsSection>
  )
}

function ServerRow({ m, className }: { m: HubMcp; className: string }) {
  const t = useT()
  return (
    <HubRow data-mcp={m.key} dim={!m.enabled} className={`gap-2 first:rounded-t-none ${className}`} onOpen={() => go(hubRoute('skills', serverKey(m.key)))}>
      <span className="min-w-0 truncate text-sub text-ink">{mcpTitle(m)}</span>
      {m.transport === 'unknown' ? null : <TransportBadge transport={m.transport} />}
      {m.target ? <span className="min-w-0 truncate font-mono text-min text-ink2">{m.target}</span> : null}
      <span className="ml-auto flex shrink-0 items-center gap-1.5">
        {m.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
        <LoginBadge m={m} />
        <PlaceBadge label={scopeLabel(m.scope, m.origin)} />
      </span>
    </HubRow>
  )
}
