// CLI 의 MCP 서버가 붙는지와, 그 CLI 의 명령으로 하는 로그인 · 다시 연결 · 상태 확인.
import * as React from 'react'
import { Badge, Button, Dot, ErrorHelpLink, Spinner, toast, type Tone } from '@tting-task-manager/ui'
import { RefreshCw } from 'lucide-react'
import { openUrl } from '../../api'
import type { HubMcp, HubMcpCheck } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act } from '../../shell/data'
import { mcpTitle } from './model'

type Shown = Pick<HubMcp, 'status' | 'needs_login'>

type Labeled = 'connected' | 'failed' | 'not_configured' | 'pending' | 'unused'
const TONE: Record<Labeled, Tone> = { connected: 'ok', failed: 'danger', not_configured: 'idle', pending: 'warn', unused: 'idle' }
const labeled = (s: HubMcp['status']): s is Labeled => !!s && s in TONE

export function McpDot({ m }: { m: Shown }) {
  const t = useT()
  if (m.needs_login) return <Dot tone="warn" label={t('skillhub.needs_login')} />
  if (!labeled(m.status)) return <Dot tone="idle" />
  return <Dot tone={TONE[m.status]} label={t(`skillhub.status_${m.status}`)} />
}

/** 쓰지 못하는 까닭이 있을 때만 붙는다 */
export function McpStatusBadge({ m }: { m: Shown }) {
  const t = useT()
  if (m.needs_login) return <Badge tone="warn">{t('skillhub.needs_login')}</Badge>
  if (m.status === 'failed') return <Badge tone="danger">{t('skillhub.status_failed')}</Badge>
  if (m.status === 'not_configured' || m.status === 'pending' || m.status === 'unused') return <Badge tone="outline">{t(`skillhub.status_${m.status}`)}</Badge>
  return null
}

/** 다시 연결을 누른 서버. 확인이 끝나면 결과를 알린다 */
const retried = new Set<string>()

export function McpActions({ m }: { m: HubMcp }) {
  const t = useT()
  const name = mcpTitle(m)
  if (m.login) {
    const url = m.login.url
    return (
      <span className="flex items-center gap-1.5" data-mcp-login={m.key}>
        <Spinner label={t('skillhub.mcp_logging_in')} className="size-3.5" />
        <span className="text-meta whitespace-nowrap text-ink2">{t('skillhub.mcp_logging_in')}</span>
        {url ? (
          <Button size="sm" variant="ghost" onClick={() => void openUrl(url)}>
            {t('skillhub.mcp_open_browser')}
          </Button>
        ) : null}
        <Button size="sm" variant="ghost" onClick={() => void act('skillhub.mcp_login_cancel', { key: m.key })}>
          {t('common.cancel')}
        </Button>
      </span>
    )
  }
  if (m.needs_login && m.can_login) {
    const login = async () => {
      if (await act('skillhub.mcp_login', { key: m.key })) toast(t('skillhub.mcp_login_started', { name }), { level: 'info' })
    }
    return (
      <Button size="sm" variant="accent" onClick={() => void login()}>
        {t('skillhub.mcp_login')}
      </Button>
    )
  }
  if (m.status === 'failed') {
    const retry = () => {
      retried.add(m.key)
      void act('skillhub.mcp_check', { provider: m.provider, key: m.key })
    }
    return (
      <Button size="sm" variant="secondary" disabled={m.checking} onClick={retry}>
        {m.checking ? <Spinner label={t('skillhub.mcp_checking')} className="size-3.5" /> : <RefreshCw />}
        {t('skillhub.mcp_reconnect')}
      </Button>
    )
  }
  return m.checking ? <Spinner label={t('skillhub.mcp_checking')} className="size-3.5" /> : null
}

/** 로그인 · 다시 연결이 끝나면 한 번 알린다 */
export function useMcpOutcomes(rows: HubMcp[]): void {
  const t = useT()
  const before = React.useRef(new Map<string, HubMcp>())
  React.useEffect(() => {
    const was = before.current
    for (const m of rows) {
      const old = was.get(m.key)
      const name = mcpTitle(m)
      if (old?.login && !m.login) {
        if (m.status === 'connected') toast(t('skillhub.mcp_login_done', { name }), { level: 'ok' })
        else toast(t('skillhub.mcp_login_not_done', { name }), { level: 'warn' })
      }
      if (retried.has(m.key) && old?.checking && !m.checking) {
        retried.delete(m.key)
        if (m.status === 'connected') toast(t('skillhub.mcp_reconnected', { name }), { level: 'ok' })
        else toast(t('skillhub.mcp_still_failed', { name }), { level: 'warn' })
      }
    }
    before.current = new Map(rows.map((m) => [m.key, m]))
  }, [rows, t])
}

/** 그 CLI 의 모든 서버에 다시 붙어 본다 */
export function McpCheckButton({ check }: { check: HubMcpCheck }) {
  const t = useT()
  if (check.running) {
    return (
      <span className="flex shrink-0 items-center gap-1.5 text-meta text-ink2" data-mcp-check={check.provider}>
        <Spinner label={t('skillhub.mcp_checking')} className="size-3.5" />
        {t('skillhub.mcp_checking')}
      </span>
    )
  }
  const when = check.checked_at ? t('skillhub.mcp_checked_at', { when: ago(check.checked_at) }) : null
  return (
    <span className="flex shrink-0 items-center gap-1.5" data-mcp-check={check.provider}>
      {check.error ? (
        <span data-error-box className="flex items-center gap-1.5">
          <span data-error-text className="max-w-60 truncate text-meta text-danger" title={check.error}>
            {t('skillhub.mcp_check_failed', { message: check.error })}
          </span>
          <ErrorHelpLink />
        </span>
      ) : when ? (
        <span className="text-meta whitespace-nowrap text-ink2">{when}</span>
      ) : null}
      <Button size="sm" variant="ghost" onClick={() => void act('skillhub.mcp_check', { provider: check.provider, force: true })}>
        <RefreshCw />
        {t('skillhub.mcp_check')}
      </Button>
    </span>
  )
}
