// 대화 기록 그리기: 말 · 도구 단계(서브에이전트 트리) · 승인 카드
import { ApprovalCard, Badge, ChatMessage, CommandOutput, DiffView, ErrorLine, type FileRef, Markdown, Spinner, StepRow, type Tone } from '@tting-task-manager/ui'
import { Bot, FileCode, Search, Terminal, Wrench } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Approval, Message, SentComment, SentFile } from '../../api-types'
import { openChatPath, SentFiles } from '../../parts/files'
import { SentComments } from '../../parts/preview/cards'
import { runRequestTask } from '../../parts/place'
import { WorkPlaceLine } from '../../parts/work-place'
import { hhmm, useT } from '../../i18n'
import { roleLabel } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { approvalView } from './approval'
import { autoOf, type Block, blocksOf, cardSlots, type Made } from './blocks'
import { stepOf, traceView } from './steps'
import { useWrittenFiles } from './written-files'

/** 부모 단계 id → 자식 단계 */
function childrenOf(lines: Message[]): Map<string, Message[]> {
  const map = new Map<string, Message[]>()
  for (const m of lines) {
    const p = m.role === 'tool' ? stepOf(m).parent : null
    if (!p) continue
    const list = map.get(p) ?? []
    list.push(m)
    map.set(p, list)
  }
  return map
}

const filesOf = (m: Message): SentFile[] => (Array.isArray(m.meta.files) ? (m.meta.files as SentFile[]) : [])
const commentsOf = (m: Message): SentComment[] | null => (Array.isArray(m.meta.comments) ? (m.meta.comments as SentComment[]) : null)


function TraceDetail({ session, id }: { session: string; id: string }) {
  const t = useT()
  const trace = useLatest('chat.trace', { session, tool_id: id })
  const r = trace.data
  if (trace.error) return <ErrorLine>{trace.error}</ErrorLine>
  if (!r) return <Spinner label={t('common.loading')} />
  const v = traceView(r)
  return v.kind === 'diff' ? <DiffView file={v.file} diff={v.diff} /> : <CommandOutput command={v.command} output={v.output} />
}

function stepIcon(name: string) {
  if (name === 'Agent' || name === 'Task') return <Bot />
  if (name === 'Bash') return <Terminal />
  if (name === 'Grep' || name === 'Glob') return <Search />
  if (name === 'Read' || name === 'Edit' || name === 'Write') return <FileCode />
  return <Wrench />
}

function StepLine({ m, kids, session, live }: { m: Message; kids: Map<string, Message[]>; session: string; live: boolean }) {
  const { id, name, summary, done, error, background } = stepOf(m)
  const [open, setOpen] = React.useState(false)
  const children = (id && kids.get(id)) || []
  const running = background === true || (live && !done)
  const tone: Tone = running ? 'warn' : error ? 'danger' : 'idle'
  const expandable = id !== null && name !== 'Agent' && name !== 'Task'
  const t = useT()
  return (
    <StepRow
      icon={stepIcon(name)}
      name={name}
      summary={summary}
      tone={tone}
      running={running}
      onExpand={expandable ? () => setOpen(true) : undefined}
      detail={expandable && open ? <TraceDetail session={session} id={id} /> : undefined}
      badge={
        <>
          {background === null ? null : <Badge>{background ? t('chat.bg_running') : t('chat.bg_done')}</Badge>}
          {children.length ? <span className="text-meta tabular-nums text-ink2">{children.length}</span> : null}
        </>
      }
    >
      {children.map((c) => (
        <StepLine key={c.seq} m={c} kids={kids} session={session} live={live} />
      ))}
    </StepRow>
  )
}

export function Transcript<T extends Made>({
  session,
  answerer,
  messages,
  live,
  busy,
  running,
  approvals,
  highlightSeq,
  onAnswered,
  failure,
  outputs,
  renderOutput,
  afterSteps,
  openInApp,
}: {
  /** 답한 쪽의 이름. 비우면 앱 이름 */
  answerer?: string
  /** 이 세션의 엔진이 지금 돌고 있나 (결과가 없는 단계를 도는 중으로 보일지) */
  running?: boolean
  approvals?: Approval[]
  failure?: string | null
  session: string
  messages: Message[]
  live?: string
  busy?: boolean
  highlightSeq?: number
  onAnswered?: () => void
  outputs?: T[]
  renderOutput?: (p: T) => React.ReactNode
  afterSteps?: (steps: Message[]) => React.ReactNode
  /** 앱 안에서 볼 수 있는 파일이면 열고 true. 아니면 OS 의 기본 앱으로 연다 */
  openInApp?: (path: string) => boolean
}) {
  const t = useT()
  // 메시지 속 로컬 파일 경로 링크 (마크다운 부품을 다시 만들지 않게 고정한다)
  const inApp = React.useRef(openInApp)
  React.useEffect(() => {
    inApp.current = openInApp
  })
  const onFile = React.useCallback((ref: FileRef) => {
    if (!inApp.current?.(ref.path)) void openChatPath(ref.path)
  }, [])
  const fileTitle = React.useCallback((path: string) => t('chat.path_open', { path }), [t])
  const findFile = useWrittenFiles(session)
  const answeredBy = answerer ?? t('common.app.name')
  const blocks = React.useMemo(() => blocksOf(messages), [messages])
  const kids = React.useMemo(() => childrenOf(messages), [messages])
  const slots = React.useMemo(() => (outputs?.length && renderOutput ? cardSlots(blocks, outputs) : new Map<number, T[]>()), [blocks, outputs, renderOutput])
  const cards = (i: number) =>
    slots.has(i) ? <div className="flex flex-col pl-1">{slots.get(i)!.map((p) => <React.Fragment key={p.id}>{renderOutput!(p)}</React.Fragment>)}</div> : null
  // 키는 첫 줄의 순번이다: 몇 번째 묶음인지로 달면 앞이 바뀔 때 뒤의 기록이 모두 새로 그려져 스크롤이 튄다
  const withCards = (b: Block, i: number, el: React.ReactNode) => (
    <React.Fragment key={b.kind === 'steps' ? b.items[0]!.seq : b.m.seq}>
      {el}
      {cards(i)}
    </React.Fragment>
  )
  // 지운 첨부는 지웠다고 보인다
  const withFiles = messages.some((m) => filesOf(m).length)
  const kept = useLatest('files.list', { session }, { skip: !withFiles, scopes: ['files', 'chat'] }).data
  const have = React.useMemo(() => (kept ? new Set(kept.items.map((f) => f.id)) : null), [kept])
  const hlRef = React.useRef<HTMLDivElement>(null)
  // 찾아온 말이 그려질 때 한 번만 간다: 새 줄이 올 때마다 가면 읽던 자리를 잃는다
  const found = highlightSeq !== undefined && messages.some((m) => m.seq === highlightSeq)
  React.useEffect(() => {
    if (found) hlRef.current?.scrollIntoView({ block: 'center' })
  }, [highlightSeq, found])
  return (
    <div className="flex flex-col gap-3">
      {cards(-1)}
      {blocks.map((b, i) => withCards(b, i, (() => {
        if (b.kind === 'steps')
          return (
            <div className="flex flex-col">
              {b.items.map((m) => (
                <StepLine key={m.seq} m={m} kids={kids} session={session} live={!!running} />
              ))}
              {afterSteps?.(b.items)}
            </div>
          )
        const m = b.m
        if (m.meta.loop_break === true)
          return (
            <ChatMessage role="system">
              {t('chat.loop_break')}
            </ChatMessage>
          )
        const auto = autoOf(m)
        if (auto === 'resume' || auto === 'delegated')
          return (
            <ChatMessage role="system">
              {t(auto === 'resume' ? 'chat.auto_resume' : 'chat.auto_delegated', { n: Array.isArray(m.meta.children) ? m.meta.children.length : 1 })}
            </ChatMessage>
          )
        if (m.role === 'system')
          return (
            <ChatMessage role="system">
              {m.text}
            </ChatMessage>
          )
        if (m.role === 'assistant' && m.meta.is_error === true)
          return (
            <ErrorLine className="px-1">
              {m.text}
            </ErrorLine>
          )
        const hl = highlightSeq === m.seq
        return (
          <div ref={hl ? hlRef : undefined}>
            <ChatMessage
              role={m.role === 'user' ? 'user' : 'assistant'}
              author={auto === 'delegate' ? t('chat.auto_delegate') : m.role === 'user' ? t('chat.me') : answeredBy}
              time={hhmm(m.at)}
              highlighted={hl}
            >
              {m.role === 'user' ? (
                <div className="flex flex-col gap-2">
                  {commentsOf(m) ? (
                    <>
                      {typeof m.meta.said === 'string' && m.meta.said.trim() ? (
                        <Markdown compact htmlAsText className="[&_p]:whitespace-pre-wrap" onLink={(h) => void openUrl(h)} onFile={onFile} findFile={findFile(m.seq)} fileTitle={fileTitle}>
                          {m.meta.said}
                        </Markdown>
                      ) : null}
                      <SentComments items={commentsOf(m)!} />
                    </>
                  ) : m.text ? (
                    <Markdown compact htmlAsText className="[&_p]:whitespace-pre-wrap" onLink={(h) => void openUrl(h)} onFile={onFile} findFile={findFile(m.seq)} fileTitle={fileTitle}>
                      {m.text}
                    </Markdown>
                  ) : null}
                  {filesOf(m).length ? <SentFiles files={filesOf(m)} have={have} /> : null}
                </div>
              ) : (
                <Markdown compact onLink={(h) => void openUrl(h)} onFile={onFile} findFile={findFile(m.seq)} fileTitle={fileTitle}>
                  {m.text ?? ''}
                </Markdown>
              )}
            </ChatMessage>
          </div>
        )
      })()))}
      {approvals?.map((a) => {
        const v = approvalView(a)
        return (
          <ApprovalCard
            key={a.request_id}
            title={a.card?.title ?? t(v.title, { tool: v.tool })}
            from={a.card?.from}
            description={!a.card && (a.description || runRequestTask(a.tool, a.input)) ? <ApprovalText approval={a} /> : undefined}
            rows={a.card?.rows ?? v.rows.map((r) => ({ label: r.label ? t(r.label) : r.name, value: r.label === 'chat.role' ? roleLabel(r.value) : r.value, code: r.code }))}
            raw={{ tool: a.tool, input: JSON.stringify(a.input ?? {}, null, 2) }}
            labels={{ allow: t('chat.allow'), deny: t('chat.deny'), raw: t('chat.approval_raw') }}
            onAllow={() => void act('chat.approve', { session, request_id: a.request_id, allow: true }).then(onAnswered)}
            onDeny={() => void act('chat.approve', { session, request_id: a.request_id, allow: false }).then(onAnswered)}
          />
        )
      })}
      {failure ? <ErrorLine className="px-1">{failure}</ErrorLine> : null}
      {live ? (
        <ChatMessage role="assistant" author={answeredBy}>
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

/** 승인 카드 글. 새 Run 을 청하는 것이면 그 Run 이 일할 곳을 함께 보인다 */
function ApprovalText({ approval }: { approval: Approval }) {
  const task = runRequestTask(approval.tool, approval.input)
  if (!approval.description && !task) return null
  return (
    <div className="flex flex-col gap-1.5">
      {approval.description}
      {task ? <WorkPlaceLine task={task} /> : null}
    </div>
  )
}
