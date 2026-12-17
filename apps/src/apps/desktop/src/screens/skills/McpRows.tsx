// CLI 의 MCP 서버 목록(안 쓴 순): 서버 · 에이전트 · 종류 · 설정한 곳 · 사용 빈도 · 토큰 · 많이 쓴 도구.
import { Badge } from '@tting-os/ui'
import type { HubMcp, McpTransport } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { approxTokens } from './format'
import { mcpTitle, type ProviderMap, readsOf, scopeLabel, serverKey, useOf } from './model'
import { ColumnHead, count, HubRow, ListBox, Pair, PlaceBadge, spentText, UsageCell } from './parts'

const TOOLS_SHOWN = 3
const COLS = { usage: 'w-36 shrink-0', tokens: 'w-36 shrink-0' }

export function TransportBadge({ transport }: { transport: McpTransport }) {
  const t = useT()
  return (
    <Badge tone="outline" className="font-mono" data-transport={transport}>
      {transport === 'unknown' ? t('skillhub.transport_unknown') : transport}
    </Badge>
  )
}

/** 로그인을 해야 쓸 수 있는 서버. 로그인은 그 CLI 에서 한다 */
export function LoginBadge({ m }: { m: Pick<HubMcp, 'needs_login'> }) {
  const t = useT()
  return m.needs_login ? <Badge tone="warn">{t('skillhub.needs_login')}</Badge> : null
}

export function McpColumns() {
  const t = useT()
  return (
    <ColumnHead>
      <span className="min-w-0 flex-1">{t('skillhub.col_server')}</span>
      <span className={COLS.usage}>{t('skillhub.col_usage')}</span>
      <span className={COLS.tokens}>{t('skillhub.col_tokens')}</span>
    </ColumnHead>
  )
}

export function McpRows({ servers, providers, onOpen }: { servers: HubMcp[]; providers: ProviderMap; onOpen: (key: string) => void }) {
  return (
    <ListBox data-testid="mcp-list">
      {servers.map((m) => (
        <McpRow key={m.key} m={m} providers={providers} onOpen={onOpen} />
      ))}
    </ListBox>
  )
}

function McpRow({ m, providers, onOpen }: { m: HubMcp; providers: ProviderMap; onOpen: (key: string) => void }) {
  const t = useT()
  const agent = providers[m.provider]
  const more = m.tools.length - TOOLS_SHOWN
  return (
    <HubRow data-mcp={m.key} dim={!m.enabled} onOpen={() => onOpen(serverKey(m.key))}>
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-sub font-medium text-ink">{mcpTitle(m)}</span>
          <AgentMark agent={m.provider} />
          <TransportBadge transport={m.transport} />
          {m.target ? <span className="min-w-0 truncate font-mono text-min text-ink2">{m.target}</span> : null}
          {m.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
          <LoginBadge m={m} />
        </div>
        <div className="mt-1 flex min-w-0 items-center gap-1.5 overflow-hidden text-meta text-ink2">
          <PlaceBadge label={scopeLabel(m.scope, m.origin)} />
          {m.tools.slice(0, TOOLS_SHOWN).map((tool) => (
            <Badge key={tool.name} tone="outline" className="min-w-0 font-mono" data-tool={tool.name}>
              <span className="max-w-32 truncate">{tool.name}</span>
              <span className="tabular-nums">{count(tool.calls)}</span>
            </Badge>
          ))}
          {more > 0 ? <span className="shrink-0 tabular-nums">{`+${more}`}</span> : null}
        </div>
      </div>
      <div className={COLS.usage}>
        <UsageCell use={useOf(m.usage)} reads={readsOf(m, providers)} agents={[m.provider]} />
      </div>
      <div className={`${COLS.tokens} flex flex-col gap-0.5`}>
        <Pair label={t('skillhub.spent_short')}>{spentText(agent.token_usage ? m.usage.tokens : null)}</Pair>
        <Pair label={t('skillhub.result_short')}>{approxTokens(m.result_tokens)}</Pair>
      </div>
    </HubRow>
  )
}
