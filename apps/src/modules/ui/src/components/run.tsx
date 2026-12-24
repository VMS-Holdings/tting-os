// 맡긴 일(Run) 작업대 부품: Run 카드 · 질문 카드 · diff 보기 · 명령 출력 · 시안 코멘트.
import * as React from 'react'
import { cn } from '../lib/cn'
import type { PaneDragProps } from '../lib/pane-drag'
import { Dot, type Tone } from './basics'

export function RunCard({
  label,
  title,
  tone,
  stateLabel,
  pulse,
  meta,
  badges,
  error,
  selected,
  onClick,
  actions,
  drag,
  corner,
  'data-testid': testId,
}: {
  /** 끌어서 옆 칸에 연다 */
  drag?: PaneDragProps
  /** `Run A` */
  label: React.ReactNode
  /** 명세 첫 줄 */
  title: React.ReactNode
  tone: Tone
  /** 없으면 상태 자리를 비운다 (기다리는 Run 은 `badges` 가 말한다) */
  stateLabel?: React.ReactNode
  pulse?: boolean
  meta?: React.ReactNode
  badges?: React.ReactNode
  /** 마지막 오류 (점 + ink2) */
  error?: React.ReactNode
  selected?: boolean
  onClick?: () => void
  actions?: React.ReactNode
  /** 머리 줄 오른쪽 끝의 단추. 눌러도 카드는 열리지 않는다 */
  corner?: React.ReactNode
  'data-testid'?: string
}) {
  return (
    <div
      role={onClick ? 'button' : undefined}
      tabIndex={onClick ? 0 : undefined}
      data-testid={testId}
      onClick={onClick}
      onKeyDown={(e) => {
        if (onClick && (e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
          e.preventDefault()
          onClick()
        }
      }}
      className={cn(
        'group flex cursor-default flex-col gap-1.5 rounded-lg border bg-panel px-3 py-2.5 transition-colors focus-visible:-outline-offset-2',
        onClick && 'hover:border-ring',
        selected ? 'border-ink' : 'border-line',
      )}
      {...drag}
    >
      <div className="flex items-center gap-2">
        <span className="text-meta font-semibold text-ink">{label}</span>
        {stateLabel ? (
          <span className="inline-flex items-center gap-1.5 text-meta text-ink2">
            <Dot tone={tone} pulse={pulse} />
            {stateLabel}
          </span>
        ) : null}
        <span className="flex-1" />
        {badges}
        {corner ? (
          <span className="-my-1 -mr-1.5 inline-flex" onClick={(e) => e.stopPropagation()}>
            {corner}
          </span>
        ) : null}
      </div>
      <div className="line-clamp-2 text-sub text-ink">{title}</div>
      {meta ? <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 text-meta text-ink2">{meta}</div> : null}
      {error ? (
        <div className="flex items-start gap-1.5 text-meta text-ink2">
          <Dot tone="danger" className="mt-1" />
          <span className="min-w-0 break-words">{error}</span>
        </div>
      ) : null}
      {actions ? (
        <div className="flex flex-wrap gap-1.5 pt-0.5" onClick={(e) => e.stopPropagation()}>
          {actions}
        </div>
      ) : null}
    </div>
  )
}

/** Run 이 결과와 함께 낸 질문 (question · why · assumed) */
export function QuestionCard({
  n,
  question,
  why,
  assumed,
  labels,
  children,
}: {
  n?: number
  question: React.ReactNode
  why: React.ReactNode
  assumed: React.ReactNode
  labels: { why: string; assumed: string }
  /** 답 입력 등. 비우면 답을 기다리지 않는 질문이다 */
  children?: React.ReactNode
}) {
  return (
    <div className={cn('rounded-lg border bg-panel px-3 py-2.5', children ? 'border-accent' : 'border-line')}>
      <div className="flex items-start gap-2">
        {n !== undefined ? (
          <span className="mt-0.5 inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-accent-soft font-mono text-min text-ink">
            {n}
          </span>
        ) : null}
        <div className="min-w-0 flex-1 text-sub font-medium text-ink">{question}</div>
      </div>
      <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-meta">
        <dt className="text-ink2">{labels.why}</dt>
        <dd className="min-w-0 text-ink">{why}</dd>
        <dt className="text-ink2">{labels.assumed}</dt>
        <dd className="min-w-0 text-ink">{assumed}</dd>
      </dl>
      {children ? <div className="mt-2">{children}</div> : null}
    </div>
  )
}

export interface TaggedLine {
  key: string
  tag: React.ReactNode
  /** 눈에 띄게 할 꼬리표 (새로 만드는 것) */
  strong?: boolean
  title: React.ReactNode
  text?: React.ReactNode
  onClick?: () => void
}

/** 꼬리표가 붙은 줄을 모은 카드 (Run 이 만들거나 고치는 지식) */
export function TaggedListCard({ title, hint, items, className, ...p }: Omit<React.ComponentProps<'div'>, 'title'> & { title: React.ReactNode; hint?: React.ReactNode; items: TaggedLine[] }) {
  return (
    <div className={cn('overflow-hidden rounded-lg border border-line bg-panel', className)} {...p}>
      <div className="flex min-h-9 items-center gap-2 px-3">
        <h3 className="text-sub font-semibold text-ink">{title}</h3>
        <span className="text-meta text-ink2 tabular-nums">{items.length}</span>
        <span className="flex-1" />
        {hint ? <span className="text-meta text-ink2">{hint}</span> : null}
      </div>
      {/* 줄의 좌우 여백(12px)이 첫 칸에 들어가므로 꼬리표 칸은 64px 가 남는다 */}
      <div className="grid grid-cols-[minmax(76px,max-content)_1fr] gap-x-2.5">
        {items.map((it) => (
          <div
            key={it.key}
            role={it.onClick ? 'button' : undefined}
            tabIndex={it.onClick ? 0 : undefined}
            onClick={it.onClick}
            onKeyDown={(e) => {
              if (it.onClick && (e.key === 'Enter' || e.key === ' ')) {
                e.preventDefault()
                it.onClick()
              }
            }}
            className={cn('col-span-2 grid cursor-default grid-cols-subgrid items-start border-t border-line px-3 py-2', it.onClick && 'hover:bg-hover focus-visible:-outline-offset-2')}
          >
            <span
              className={cn(
                'inline-flex h-5 items-center justify-center rounded-sm border px-1.5 text-min font-medium whitespace-nowrap',
                it.strong ? 'border-transparent bg-accent-soft text-accent' : 'border-line text-ink2',
              )}
            >
              {it.tag}
            </span>
            <div className="min-w-0">
              <div className="text-sub font-medium text-ink">{it.title}</div>
              {it.text ? <p className="mt-0.5 text-meta text-ink2">{it.text}</p> : null}
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}

/** 통합 diff 한 덩이. + 줄은 ok 테두리, − 줄은 danger 테두리 (글자는 ink) */
export function DiffView({ diff, file, className }: { diff: string; file?: React.ReactNode; className?: string }) {
  const lines = diff.split('\n').slice(0, 400)
  return (
    <div className={cn('overflow-hidden rounded-md border border-line bg-panel', className)}>
      {file ? <div className="border-b border-line px-2.5 py-1 font-mono text-meta text-ink2">{file}</div> : null}
      <pre className="overflow-x-auto py-1 font-mono text-meta leading-relaxed">
        {lines.map((l, i) => {
          const add = l.startsWith('+')
          const del = l.startsWith('-')
          const hunk = l.startsWith('@@')
          return (
            <div
              key={i}
              className={cn(
                'border-l-2 px-2.5 whitespace-pre',
                add ? 'border-ok bg-hover text-ink' : del ? 'border-danger bg-hover text-ink' : 'border-transparent',
                hunk ? 'text-ink2' : !add && !del && 'text-ink2',
              )}
            >
              <span aria-hidden className="mr-2 inline-block w-2 text-ink2 select-none">
                {add ? '+' : del ? '−' : ' '}
              </span>
              {add || del ? l.slice(1) : l}
            </div>
          )
        })}
      </pre>
    </div>
  )
}

/** 명령 · 출력 한 덩이 */
export function CommandOutput({ command, output, exitCode }: { command: string; output?: string; exitCode?: number | null }) {
  return (
    <div className="overflow-hidden rounded-md border border-line bg-panel">
      <div className="flex items-center gap-2 border-b border-line px-2.5 py-1 font-mono text-meta text-ink">
        <span aria-hidden className="text-ink2">
          $
        </span>
        <span className="min-w-0 flex-1 truncate">{command}</span>
        {exitCode !== undefined && exitCode !== null ? (
          <span className="inline-flex items-center gap-1 text-ink2">
            <Dot tone={exitCode === 0 ? 'ok' : 'danger'} />
            {exitCode}
          </span>
        ) : null}
      </div>
      {output ? <pre className="max-h-48 overflow-auto px-2.5 py-1.5 font-mono text-meta whitespace-pre-wrap text-ink2">{output}</pre> : null}
    </div>
  )
}

/** 시안 코멘트 한 줄 (c1 · 앵커/인용 · 본문 · 상태) */
export function CommentItem({
  n,
  target,
  file,
  body,
  state,
  stateLabel,
  note,
  noteBy,
  flag,
  actions,
  onClick,
  selected,
}: {
  n: number
  /** 앵커 이름 또는 인용 */
  target?: React.ReactNode
  /** 할 일 전체를 볼 때 결과물 이름 */
  file?: React.ReactNode
  body: React.ReactNode
  state: 'draft' | 'sent' | 'addressed' | 'declined'
  stateLabel: React.ReactNode
  /** AI 의 답 한 줄 */
  note?: React.ReactNode
  noteBy?: React.ReactNode
  /** 위치 옆 작은 표시 (원문 바뀜) */
  flag?: React.ReactNode
  /** 고치기 · 지우기 */
  actions?: React.ReactNode
  onClick?: () => void
  selected?: boolean
}) {
  const tone: Tone = state === 'addressed' ? 'ok' : state === 'declined' ? 'warn' : state === 'sent' ? 'ink' : 'accent'
  return (
    <div
      role={onClick ? 'button' : undefined}
      tabIndex={onClick ? 0 : undefined}
      onClick={onClick}
      onKeyDown={onClick ? (e) => (e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget && onClick() : undefined}
      data-comment={n}
      className={cn('flex cursor-default gap-2.5 rounded-md px-2.5 py-2 focus-visible:-outline-offset-2', onClick && 'hover:bg-hover', selected && 'bg-selected')}
    >
      <span className="mt-0.5 font-mono text-meta font-semibold text-ink">c{n}</span>
      <div className="min-w-0 flex-1">
        {file ? <div className="truncate text-min text-ink2">{file}</div> : null}
        {target || flag ? (
          <div className="flex min-w-0 items-center gap-1.5">
            {target ? <span className="min-w-0 truncate font-mono text-meta text-ink2">{target}</span> : null}
            {flag ? <span className="shrink-0 rounded-sm bg-muted px-1 text-min text-ink2">{flag}</span> : null}
          </div>
        ) : null}
        <div className="text-sub text-ink">{body}</div>
        {note ? (
          <div className="mt-1.5 rounded-md bg-tertiary px-2 py-1.5 text-meta text-ink">
            {noteBy ? <div className="text-min font-semibold text-ink2">{noteBy}</div> : null}
            {note}
          </div>
        ) : null}
        {actions ? <div className="mt-1 flex gap-2.5 text-min text-ink2">{actions}</div> : null}
      </div>
      <span className="mt-0.5 inline-flex shrink-0 items-center gap-1.5 text-meta text-ink2">
        <Dot tone={tone} />
        {stateLabel}
      </span>
    </div>
  )
}
