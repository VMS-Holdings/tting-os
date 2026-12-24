// 세션의 토큰: 머리 줄 · Run 정보에 놓는 막대와 숫자, 누르면 열리는 패널 (문맥의 구성 · 지금까지 쓴 양)
import { cn, MiniMeter, PartsBar, PartSwatch, type PartTone, Popover, PopoverContent, PopoverTrigger } from '@tting-task-manager/ui'
import * as React from 'react'
import type { ContextParts, Session, SessionContext } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { modelLabel, splitModel } from '../../parts/models'
import { contextPercent, hasTokens, type MessageRow, messageRows, partRows, share, spentTotal, tokenAmount, toolName } from './token-usage'

/** CLI 가 주는 항목 이름마다의 색과 문구. 모르는 항목은 CLI 의 이름 그대로 보인다 */
const PARTS: Record<string, { tone: PartTone; label: MsgKey }> = {
  messages: { tone: 'messages', label: 'chat.tokens_part_messages' },
  mcp_tools: { tone: 'mcp', label: 'chat.tokens_part_mcp_tools' },
  system_tools: { tone: 'tools', label: 'chat.tokens_part_system_tools' },
  skills: { tone: 'skills', label: 'chat.tokens_part_skills' },
  mcp_instructions: { tone: 'notes', label: 'chat.tokens_part_mcp_instructions' },
  system_prompt: { tone: 'system', label: 'chat.tokens_part_system_prompt' },
  memory_files: { tone: 'memory', label: 'chat.tokens_part_memory_files' },
  custom_agents: { tone: 'agents', label: 'chat.tokens_part_custom_agents' },
}
const MESSAGE_ROWS: Record<MessageRow, MsgKey> = {
  user: 'chat.tokens_msg_user',
  assistant: 'chat.tokens_msg_assistant',
  tool_calls: 'chat.tokens_msg_tool_calls',
  tool_results: 'chat.tokens_msg_tool_results',
  attachments: 'chat.tokens_msg_attachments',
}
const toneOf = (id: string): PartTone => PARTS[id]?.tone ?? 'other'

export function TokenMeter({ session, name, detailed, className }: { session: Session; /** 패널 머리에서 모델 앞에 적는 이름 (`Run A`) */ name?: string; /** %와 지금까지 쓴 양도 함께 적는다 (Run 의 정보 줄) */ detailed?: boolean; className?: string }) {
  const t = useT()
  if (!hasTokens(session)) return null
  const who = [name, modelLabel(splitModel(session.model).model)].filter(Boolean).join(' · ')
  const c = session.context
  const pct = contextPercent(c)
  const spent = t('chat.tokens_so_far', { n: tokenAmount(spentTotal(session.tokens)) })
  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={t('chat.tokens')}
          data-testid="token-meter"
          className={cn('-mx-1.5 inline-flex h-7 cursor-default items-center gap-1.5 rounded-sm px-1.5 text-meta whitespace-nowrap text-ink2 tabular-nums hover:bg-hover hover:text-ink aria-expanded:bg-hover aria-expanded:text-ink', className)}
        >
          {pct === null ? null : <MiniMeter percent={pct} />}
          {c ? (
            <span>
              <span className="font-medium text-ink">{tokenAmount(c.tokens)}</span>
              {c.max ? ` / ${tokenAmount(c.max)}` : ''}
              {detailed && pct !== null ? ` · ${Math.round(pct)}%` : ''}
            </span>
          ) : null}
          {detailed || !c ? <span>{spent}</span> : null}
        </button>
      </PopoverTrigger>
      <PopoverContent align="start" collisionPadding={12} className="max-h-(--radix-popover-content-available-height) w-inspector overflow-auto p-0 text-meta" data-testid="token-panel" aria-label={t('chat.tokens')}>
        <Section>
          <Head title={t('chat.tokens')} side={who} />
          {c ? <ContextBlock context={c} engine={session.engine} /> : null}
        </Section>
        <Section>
          <Head title={t('chat.tokens_spent')} side={`${tokenAmount(spentTotal(session.tokens))} · $${session.cost_usd.toFixed(2)}`} />
          <dl className="grid grid-cols-2 gap-x-6 gap-y-0.75">
            <Spent k={t('chat.tokens_output')} v={tokenAmount(session.tokens.output)} />
            <Spent k={t('chat.tokens_cache_write')} v={tokenAmount(session.tokens.cache_write)} />
            <Spent k={t('chat.tokens_cache_read')} v={tokenAmount(session.tokens.cache_read)} />
            <Spent k={t('chat.tokens_input')} v={tokenAmount(session.tokens.input)} />
            <Spent k={t('chat.tokens_turns')} v={t('chat.tokens_turns_n', { n: session.turns })} />
          </dl>
        </Section>
      </PopoverContent>
    </Popover>
  )
}

function Section({ children }: { children: React.ReactNode }) {
  return <div className="border-line px-4 py-3 not-first:border-t">{children}</div>
}

function Head({ title, side }: { title: string; side: string }) {
  return (
    <div className="mb-1.5 flex items-baseline justify-between gap-2">
      <h3 className="text-sub font-semibold text-ink">{title}</h3>
      <span className="min-w-0 truncate text-ink2 tabular-nums">{side}</span>
    </div>
  )
}

function Spent({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex justify-between gap-2">
      <dt className="text-ink2">{k}</dt>
      <dd className="text-ink tabular-nums">{v}</dd>
    </div>
  )
}

function ContextBlock({ context: c, engine }: { context: SessionContext; engine: Session['engine'] }) {
  const t = useT()
  const pct = contextPercent(c)
  return (
    <>
      <div className="mb-1.5 flex items-baseline justify-between">
        <span className="text-body font-semibold text-ink" data-testid="token-context">
          {pct === null ? t('chat.tokens_context') : t('chat.tokens_context_used', { pct: Math.round(pct) })}
        </span>
        <span className="text-ink2 tabular-nums">{c.max ? `${tokenAmount(c.tokens)} / ${tokenAmount(c.max)}` : tokenAmount(c.tokens)}</span>
      </div>
      {c.parts && c.max ? (
        <Parts parts={c.parts} max={c.max} />
      ) : (
        <>
          {pct === null ? null : <PartsBar className="mb-3" parts={[{ id: 'messages', percent: Math.max(pct, 1), tone: 'messages' }]} />}
          {engine === 'agy' ? (
            <p className="text-ink2" data-testid="token-no-parts">
              {t('chat.tokens_agy_no_parts')}
            </p>
          ) : null}
        </>
      )}
    </>
  )
}

function Parts({ parts, max }: { parts: ContextParts; max: number }) {
  const t = useT()
  const rows = partRows(parts)
  const tools = parts.tools.map((x) => `${toolName(x.name)} ${tokenAmount(x.tokens)}`).join(' · ')
  return (
    <>
      <PartsBar className="mb-3" parts={rows.map((p) => ({ id: p.id, percent: (p.tokens / max) * 100, tone: toneOf(p.id) }))} />
      <div className="grid grid-cols-[auto_1fr_auto_auto] items-center gap-x-2 gap-y-0.75" data-testid="token-parts">
        {rows.map((p) => {
          const known = PARTS[p.id]
          return (
            <React.Fragment key={p.id}>
              <Row part swatch={<PartSwatch tone={toneOf(p.id)} />} name={known ? t(known.label) : p.name} tokens={p.tokens} max={max} />
              {p.id === 'messages' ? (
                <>
                  {messageRows(parts).map((m) => (
                    <Row key={m.id} sub name={t(MESSAGE_ROWS[m.id])} tokens={m.tokens} />
                  ))}
                  {tools ? <span className="col-start-2 -col-end-1 pl-3 text-ink2 tabular-nums">{tools}</span> : null}
                </>
              ) : null}
            </React.Fragment>
          )
        })}
        <Row dim swatch={<PartSwatch />} name={t('chat.tokens_buffer')} tokens={parts.buffer} max={max} />
        <Row dim swatch={<PartSwatch />} name={t('chat.tokens_free')} tokens={parts.free} max={max} />
      </div>
    </>
  )
}

function Row({ swatch, name, tokens, max, part, sub, dim }: { swatch?: React.ReactNode; name: string; tokens: number; max?: number; part?: boolean; sub?: boolean; dim?: boolean }) {
  return (
    <>
      <span className="flex w-3.5 items-center">{swatch}</span>
      <span data-part-name={part || undefined} className={cn('min-w-0 truncate', sub ? 'pl-3 text-ink2' : dim ? 'text-ink2' : 'text-ink')}>
        {name}
      </span>
      <span className="text-right text-ink2 tabular-nums">{tokenAmount(tokens)}</span>
      <span className={cn('w-12.5 text-right tabular-nums', dim ? 'text-ink2' : 'text-ink')}>{max ? share(tokens, max) : ''}</span>
    </>
  )
}
