// 「CLI 에 설치」 창: tting-task-manager 의 MCP · 스킬을 에이전트마다 켜고 끈다. 목록에 없는 AI 는 주소를 복사해 더한다.
import { Button, Dialog, DialogContent, ErrorLine, Section, SkeletonList, Switch, cn } from '@tting-task-manager/ui'
import * as React from 'react'
import type { AgentProvider, HubSetup, HubSetupAgent, HubSetupPart } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { AGENT_NAMES } from '../../parts/agents'
import { CodeLine } from '../../parts/code-line'
import { act, useLatest } from '../../shell/data'
import { isInstalled } from './model'
import { DASH } from './parts'

const COLS = { usage: 'w-36 shrink-0', mcp: 'w-12 shrink-0', skill: 'w-36 shrink-0' }

/** 도는 중인 스위치(`에이전트:부분`)와 그것이 갈 쪽 */
type Pending = Record<string, boolean>
type Turn = (agent: AgentProvider, part: HubSetupPart, on: boolean) => Promise<void>

export function SetupDialog({ onClose }: { onClose: () => void }) {
  const t = useT()
  const q = useLatest('skillhub.setup', {}, { scopes: ['skillhub'] })
  const [pending, setPending] = React.useState<Pending>({})
  const turn: Turn = async (agent, part, on) => {
    const id = `${agent}:${part}`
    setPending((p) => ({ ...p, [id]: on }))
    const next = await act('skillhub.setup_set', { agent, part, on })
    if (next) q.set(next)
    setPending(({ [id]: _, ...rest }) => rest)
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent title={t('skillhub.setup_title')} description={t('skillhub.setup_description')} closeLabel={t('common.close')} data-testid="setup-dialog">
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {q.error}
          </ErrorLine>
        ) : q.data ? (
          <Loaded setup={q.data} pending={pending} turn={turn} />
        ) : (
          <SkeletonList rows={4} />
        )}
      </DialogContent>
    </Dialog>
  )
}

function Loaded({ setup, pending, turn }: { setup: HubSetup; pending: Pending; turn: Turn }) {
  const t = useT()
  const here = setup.agents.filter((a) => a.installed)
  const absent = setup.agents.filter((a) => !a.installed)
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-2">
        {here.length ? (
          <>
            <div aria-hidden className="flex items-center gap-3 px-3 text-meta text-ink2">
              <span className="min-w-0 flex-1">{t('skillhub.filter_agent')}</span>
              <span className={COLS.usage}>{t('skillhub.tab_usage')}</span>
              <span className={COLS.mcp}>{t('skillhub.tab_mcp')}</span>
              <span className={COLS.skill}>{t('skillhub.kind_skill')}</span>
            </div>
            <div className="divide-y divide-line rounded-lg border border-line">
              {here.map((a) => (
                <AgentRow key={a.agent} a={a} pending={pending} turn={turn} />
              ))}
            </div>
          </>
        ) : null}
        {absent.length ? <p data-testid="setup-absent" className="text-meta text-ink2">{t('skillhub.setup_absent', { names: absent.map((a) => AGENT_NAMES[a.agent]).join(' · ') })}</p> : null}
      </div>
      <Section title={t('skillhub.setup_other')}>
        <p className="mb-2 text-meta text-ink2">{t('skillhub.setup_other_hint')}</p>
        <CodeLine text={setup.mcp_url} />
      </Section>
    </div>
  )
}

function AgentRow({ a, pending, turn }: { a: HubSetupAgent; pending: Pending; turn: Turn }) {
  const t = useT()
  const name = AGENT_NAMES[a.agent]
  const recording = t(a.usage === 'none' ? 'skillhub.setup_not_recording' : 'skillhub.setup_recording')
  const missing = a.mcp === 'unavailable'
  const part = (id: HubSetupPart, on: boolean, label: string, disabled = false) => {
    const going = pending[`${a.agent}:${id}`]
    return <Switch data-part={id} checked={going ?? on} disabled={disabled || going !== undefined} onCheckedChange={(v) => void turn(a.agent, id, v)} aria-label={`${name} · ${label}`} />
  }
  return (
    <div data-setup={a.agent} className="flex flex-col gap-1 px-3 py-2">
      <div className="flex min-h-7 items-center gap-3">
        <span className="flex min-w-0 flex-1">
          <AgentMark agent={a.agent} size="plain" className="text-sub font-medium text-ink" />
        </span>
        <span className={cn(COLS.usage, 'flex items-center gap-2 text-meta text-ink2')}>
          {a.needs_hook ? part('hook', a.usage !== 'none', t('skillhub.tab_usage')) : null}
          <span data-recording={a.usage !== 'none'}>{recording}</span>
        </span>
        <span className={cn(COLS.mcp, 'flex')}>{part('mcp', a.mcp === 'installed', t('skillhub.tab_mcp'), missing)}</span>
        <span className={cn(COLS.skill, 'flex items-center gap-2')}>
          {a.skill === 'unavailable' ? (
            <span role="img" aria-label={t('skillhub.cannot_install')} className="text-meta text-ink2">
              {DASH}
            </span>
          ) : (
            part('skill', isInstalled(a.skill), t('skillhub.kind_skill'))
          )}
          {a.skill === 'differs' ? (
            <Button size="sm" disabled={pending[`${a.agent}:skill`] !== undefined} onClick={() => void turn(a.agent, 'skill', true)}>
              {t('skillhub.setup_update')}
            </Button>
          ) : null}
        </span>
      </div>
      {missing ? <p className="text-meta text-ink2">{t('skillhub.setup_no_cli', { provider: name })}</p> : null}
    </div>
  )
}
