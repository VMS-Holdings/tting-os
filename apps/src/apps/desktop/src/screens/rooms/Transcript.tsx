// 대화 기록 그리기: 말 · 도구 단계(서브에이전트 트리) · 승인 카드
import { ApprovalCard, Badge, ChatMessage, CommandOutput, DiffView, ErrorLine, Markdown, Spinner, StepRow, type Tone } from '@tting-os/ui'
import { Bot, FileCode, Search, Terminal, Wrench } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Message } from '../../api-types'
import { hhmm, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'

type Block = { kind: 'msg'; m: Message } | { kind: 'steps'; items: Message[] }

const toolId = (m: Message) => (typeof m.meta.tool_id === 'string' ? m.meta.tool_id : null)
const parentOf = (m: Message) => (typeof m.meta.parent === 'string' ? m.meta.parent : null)

/** 부모 Agent 가 대화 안에 있는 단계는 메인 흐름에서 빼고 그 아래에 그린다 */
function blocksOf(lines: Message[]): Block[] {
  const ids = new Set(lines.filter((m) => m.role === 'tool').map(toolId))
  const out: Block[] = []
  for (const m of lines) {
    if (m.role === 'tool') {
      const p = parentOf(m)
      if (p && ids.has(p)) continue
      const last = out[out.length - 1]
      if (last?.kind === 'steps') last.items.push(m)
      else out.push({ kind: 'steps', items: [m] })
    } else out.push({ kind: 'msg', m })
  }
  return out
}

/** 부모 단계 id → 자식 단계 */
function childrenOf(lines: Message[]): Map<string, Message[]> {
  const map = new Map<string, Message[]>()
  for (const m of lines) {
    const p = m.role === 'tool' ? parentOf(m) : null
    if (!p) continue
    const list = map.get(p) ?? []
    list.push(m)
    map.set(p, list)
  }
  return map
}

function TraceDetail({ session, id }: { session: string; id: string }) {
  const t = useT()
  const trace = useLatest('chat.trace', { session, tool_id: id })
  const r = trace.data
  if (trace.error) return <ErrorLine>{trace.error}</ErrorLine>
  if (!r) return <Spinner label={t('common.loading')} />
  if (r.kind === 'changes') return <DiffView file={String(r.file ?? '')} diff={String(r.diff ?? '')} />
  if (r.kind === 'command')
    return <CommandOutput command={String(r.command ?? '')} output={String(r.output ?? '')} exitCode={typeof r.exit_code === 'number' ? r.exit_code : null} />
  return (
    <CommandOutput
      command={`${String(r.server ?? 'mcp')} · ${String(r.tool ?? '')} ${JSON.stringify(r.input ?? {})}`}
      output={typeof r.output === 'string' ? r.output : JSON.stringify(r.output, null, 2)}
    />
  )
}

function stepIcon(name: string) {
  if (name === 'Agent' || name === 'Task') return <Bot />
  if (name === 'Bash') return <Terminal />
  if (name === 'Grep' || name === 'Glob') return <Search />
  if (name === 'Read' || name === 'Edit' || name === 'Write') return <FileCode />
  return <Wrench />
}

function Step({ m, kids, session }: { m: Message; kids: Map<string, Message[]>; session: string }) {
  const id = toolId(m) ?? String(m.seq)
  const [open, setOpen] = React.useState(false)
  const children = kids.get(id) ?? []
  const done = m.meta.done !== false
  const tone: Tone = !done ? 'accent' : m.meta.is_error ? 'danger' : 'ok'
  const name = String(m.meta.name ?? 'tool')
  const isAgent = name === 'Agent' || name === 'Task'
  const bg = m.meta.background === true
  const t = useT()
  return (
    <StepRow
      icon={stepIcon(name)}
      name={name}
      summary={String(m.meta.summary ?? '')}
      tone={tone}
      running={!done}
      onExpand={isAgent ? undefined : () => setOpen(true)}
      detail={!isAgent && open ? <TraceDetail session={session} id={id} /> : undefined}
      badge={
        <>
          {bg ? <Badge tone={done ? 'neutral' : 'accent'}>{done ? t('chat.bg_done') : t('chat.bg_running')}</Badge> : null}
          {children.length ? <span className="text-meta tabular-nums text-ink2">{children.length}</span> : null}
        </>
      }
    >
      {children.map((c) => (
        <Step key={c.seq} m={c} kids={kids} session={session} />
      ))}
    </StepRow>
  )
}

export function Transcript({
  session,
  messages,
  live,
  busy,
  highlightSeq,
  onAnswered,
  failure,
}: {
  failure?: string | null
  session: string
  messages: Message[]
  live?: string
  busy?: boolean
  highlightSeq?: number
  onAnswered?: () => void
}) {
  const t = useT()
  const blocks = React.useMemo(() => blocksOf(messages), [messages])
  const kids = React.useMemo(() => childrenOf(messages), [messages])
  const hlRef = React.useRef<HTMLDivElement>(null)
  React.useEffect(() => {
    hlRef.current?.scrollIntoView({ block: 'center' })
  }, [highlightSeq, messages.length])
  return (
    <div className="flex flex-col gap-3">
      {blocks.map((b, i) => {
        if (b.kind === 'steps')
          return (
            <div key={`s${i}`} className="flex flex-col">
              {b.items.map((m) => (
                <Step key={m.seq} m={m} kids={kids} session={session} />
              ))}
            </div>
          )
        const m = b.m
        if (m.role === 'approval') {
          const answered = m.meta.answered
          return (
            <ApprovalCard
              key={m.seq}
              tool={String(m.meta.tool ?? '')}
              description={typeof m.meta.description === 'string' ? m.meta.description : undefined}
              input={JSON.stringify(m.meta.input ?? {}, null, 2)}
              labels={{ title: t('chat.approval_title'), allow: t('chat.allow'), deny: t('chat.deny') }}
              answered={answered ? (answered === 'allow' ? t('chat.allowed') : t('chat.denied')) : undefined}
              onAllow={() => void act('chat.approve', { session, request_id: String(m.meta.request_id), allow: true }).then(onAnswered)}
              onDeny={() => void act('chat.approve', { session, request_id: String(m.meta.request_id), allow: false }).then(onAnswered)}
            />
          )
        }
        if (m.meta.loop_break === true)
          return (
            <ChatMessage key={m.seq} role="system">
              {t('chat.loop_break')}
            </ChatMessage>
          )
        if (m.role === 'system')
          return (
            <ChatMessage key={m.seq} role="system">
              {m.text}
            </ChatMessage>
          )
        if (m.role === 'assistant' && m.meta.is_error === true)
          return (
            <ErrorLine key={m.seq} className="px-1">
              {m.text}
            </ErrorLine>
          )
        const hl = highlightSeq === m.seq
        return (
          <div key={m.seq} ref={hl ? hlRef : undefined}>
            <ChatMessage
              role={m.role === 'user' ? 'user' : 'assistant'}
              author={m.role === 'user' ? t('chat.me') : t('common.app.name')}
              time={hhmm(m.at)}
              highlighted={hl}
            >
              {m.role === 'user' ? (
                <div className="text-sub whitespace-pre-wrap">{m.text}</div>
              ) : (
                <Markdown compact onLink={(h) => void openUrl(h)}>
                  {m.text ?? ''}
                </Markdown>
              )}
            </ChatMessage>
          </div>
        )
      })}
      {failure ? <ErrorLine className="px-1">{failure}</ErrorLine> : null}
      {live ? (
        <ChatMessage role="assistant" author={t('common.app.name')}>
          <Markdown compact>{live}</Markdown>
        </ChatMessage>
      ) : busy ? (
        <div className="flex items-center gap-2 px-1 text-meta text-ink2">
          <Spinner className="size-3.5" label={t('chat.thinking')} />
          {t('chat.thinking')}
        </div>
      ) : null}
    </div>
  )
}
