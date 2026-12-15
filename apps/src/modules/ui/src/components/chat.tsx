// 대화 부품: 말 한 덩이 · 도구 단계(서브에이전트 트리) · 승인 카드 · 입력칸.
import { ArrowUp, ChevronRight, Square } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'
import { Dot, type Tone } from './basics'

export function ChatMessage({
  role,
  author,
  time,
  children,
  className,
  highlighted,
}: {
  role: 'user' | 'assistant' | 'system'
  author?: React.ReactNode
  time?: React.ReactNode
  children: React.ReactNode
  className?: string
  highlighted?: boolean
}) {
  if (role === 'system') {
    return (
      <div className={cn('flex items-center gap-2 py-1 text-meta text-ink2', className)}>
        <span aria-hidden className="h-px flex-1 bg-line" />
        <span className="shrink-0">{children}</span>
        <span aria-hidden className="h-px flex-1 bg-line" />
      </div>
    )
  }
  const user = role === 'user'
  return (
    <div className={cn('flex flex-col gap-1', user ? 'items-end' : 'items-start', className)}>
      {author || time ? (
        <div className="flex items-center gap-2 px-1 text-meta text-ink2">
          {author ? <span className="font-medium">{author}</span> : null}
          {time ? <span className="text-meta tabular-nums">{time}</span> : null}
        </div>
      ) : null}
      <div
        className={cn(
          'max-w-[min(680px,92%)] min-w-0 rounded-lg text-ink',
          user ? 'bg-selected px-3 py-2' : 'w-full px-1 py-0.5',
          highlighted && 'ring-2 ring-accent',
        )}
      >
        {children}
      </div>
    </div>
  )
}

/** 도구 단계 한 줄. children 은 서브에이전트 단계 (트리). */
export function StepRow({
  icon,
  name,
  summary,
  tone = 'idle',
  running,
  defaultOpen,
  onExpand,
  detail,
  children,
  badge,
}: {
  icon?: React.ReactNode
  name: React.ReactNode
  summary?: React.ReactNode
  tone?: Tone
  running?: boolean
  defaultOpen?: boolean
  /** 처음 펼칠 때 (지연 트랜스크립트 로드) */
  onExpand?: () => void
  /** 펼쳤을 때 보이는 상세 (diff · 명령 출력) */
  detail?: React.ReactNode
  /** 하위 단계 */
  children?: React.ReactNode
  badge?: React.ReactNode
}) {
  const [open, setOpen] = React.useState(!!defaultOpen)
  const expandedOnce = React.useRef(false)
  const hasChildren = React.Children.count(children) > 0
  const expandable = hasChildren || detail !== undefined || !!onExpand
  return (
    <div className="min-w-0">
      <button
        type="button"
        aria-expanded={expandable ? open : undefined}
        disabled={!expandable}
        onClick={() => {
          const next = !open
          setOpen(next)
          if (next && !expandedOnce.current) {
            expandedOnce.current = true
            onExpand?.()
          }
        }}
        className="tap-target flex h-7 w-full min-w-0 cursor-default items-center gap-2 rounded-md px-1.5 text-left text-meta text-ink2 hover:bg-hover disabled:hover:bg-transparent [&_svg]:size-3.5 [&_svg]:shrink-0"
      >
        <ChevronRight className={cn('transition-transform', open && 'rotate-90', !expandable && 'invisible')} />
        <Dot tone={tone} pulse={running} />
        {icon}
        <span className="shrink-0 font-mono text-ink">{name}</span>
        {summary ? <span className="min-w-0 flex-1 truncate">{summary}</span> : <span className="flex-1" />}
        {badge}
      </button>
      {open ? (
        <div className="ml-[13px] border-l border-line pl-3">
          {detail ? <div className="py-1">{detail}</div> : null}
          {children}
        </div>
      ) : null}
    </div>
  )
}

/** 승인 요청 카드 (대화 중 도구 허락): 무엇을 하려는지 사람 말로, 도구가 받은 원문은 접어 둔다 */
export function ApprovalCard({
  title,
  description,
  rows = [],
  raw,
  onAllow,
  onDeny,
  labels,
  answered,
}: {
  title: string
  /** 왜 하려는지 (에이전트가 적은 한 줄) */
  description?: React.ReactNode
  rows?: { label: string; value: React.ReactNode; code?: boolean }[]
  /** 도구 이름과 받은 입력 원문 */
  raw?: { tool: string; input: string }
  onAllow: () => void
  onDeny: () => void
  labels: { allow: string; deny: string; raw: string }
  answered?: React.ReactNode
}) {
  return (
    <div data-approval className={cn('rounded-lg border bg-panel', answered ? 'border-line' : 'border-accent')}>
      <div className="flex items-center gap-2 border-b border-line px-3 py-2">
        <Dot tone="accent" pulse={!answered} />
        <span className="text-sub font-medium text-ink">{title}</span>
      </div>
      <div className="flex flex-col gap-2 px-3 py-2.5">
        {description ? <div className="text-sub text-ink">{description}</div> : null}
        {rows.length ? (
          <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sub">
            {rows.map((r) => (
              <React.Fragment key={r.label}>
                <dt className="text-ink2">{r.label}</dt>
                <dd className={cn('min-w-0 break-words text-ink', r.code && 'font-mono text-meta')}>{r.value}</dd>
              </React.Fragment>
            ))}
          </dl>
        ) : null}
        {raw ? (
          <details className="text-meta text-ink2">
            <summary className="cursor-default select-none hover:text-ink">{labels.raw}</summary>
            <div className="mt-1 font-mono">{raw.tool}</div>
            <pre className="mt-1 max-h-40 overflow-auto rounded-md border border-line bg-hover px-2.5 py-2 font-mono text-ink">{raw.input}</pre>
          </details>
        ) : null}
        {answered ? (
          <div className="text-meta text-ink2">{answered}</div>
        ) : (
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={onDeny}
              className="inline-flex h-7 cursor-default items-center rounded-md border border-input bg-panel px-2.5 text-meta font-medium text-ink hover:bg-muted"
            >
              {labels.deny}
            </button>
            <button
              type="button"
              onClick={onAllow}
              className="inline-flex h-7 cursor-default items-center rounded-md bg-ink px-2.5 text-meta font-medium text-bg hover:opacity-90"
            >
              {labels.allow}
            </button>
          </div>
        )}
      </div>
    </div>
  )
}

/**
 * 떠 있는 입력. 새 할 일과 방의 대화가 같은 이 부품을 쓴다 (`FloatDock` 안에 놓는다).
 * 글 칸은 내용만큼 위로 늘고 `float-text` 에서 스크롤한다. 아래 줄: 보낼 곳 · 도구(모델 · 담당자 …) · 단축키 안내 · 보내기.
 * Enter 보내기 · Shift+Enter 줄바꿈 · ⌘Enter 는 `onSubmit(true)`. 한글 조합 중 Enter 와 빈 글은 보내지 않는다.
 */
export function FloatComposer({
  value,
  onChange,
  onSubmit,
  onStop,
  onEscape,
  busy,
  placeholder,
  target,
  tools,
  hint,
  top,
  labels,
  disabled,
  ref,
  ...p
}: Omit<React.ComponentProps<'div'>, 'onChange' | 'onSubmit' | 'ref'> & {
  value: string
  onChange: (v: string) => void
  /** `mod`: ⌘ · Ctrl 을 누른 채 보냈다 */
  onSubmit: (mod: boolean) => void
  onStop?: () => void
  /** true 를 돌려주면 Esc 를 여기서 끝낸다 */
  onEscape?: () => boolean | void
  busy?: boolean
  placeholder?: string
  /** 보낼 곳 (아래 줄 맨 앞) */
  target?: React.ReactNode
  /** 모델 고르기 · 담당자 · 기한 · 프로젝트 */
  tools?: React.ReactNode
  /** 보내기 단추 앞의 단축키 안내. 좁으면 감춘다 */
  hint?: React.ReactNode
  /** 글 칸 위 (비슷한 할 일 경고 · 모델 안내) */
  top?: React.ReactNode
  labels: { send: string; stop: string }
  disabled?: boolean
  ref?: React.Ref<HTMLTextAreaElement>
}) {
  const area = React.useRef<HTMLTextAreaElement | null>(null)
  const setArea = React.useCallback(
    (el: HTMLTextAreaElement | null) => {
      area.current = el
      if (typeof ref === 'function') ref(el)
      else if (ref) ref.current = el
    },
    [ref],
  )
  // 내용만큼 위로 늘린다 (field-sizing 이 없는 웹뷰에서도 같게)
  React.useLayoutEffect(() => {
    const el = area.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${el.scrollHeight}px`
  }, [value])
  return (
    <div data-float-composer className="@container/float rounded-xl border border-input bg-panel shadow-pop focus-within:border-ring" {...p}>
      {top ? <div className="flex flex-col gap-2 px-2 pt-2">{top}</div> : null}
      <textarea
        ref={setArea}
        value={value}
        rows={2}
        disabled={disabled}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            // 입력이 Esc 를 썼으면(불러낸 입력 닫기) 화면의 Esc 는 하지 않는다
            if (onEscape?.()) (e.preventDefault(), e.stopPropagation())
            return
          }
          if (e.key !== 'Enter' || e.nativeEvent.isComposing || e.shiftKey) return
          e.preventDefault()
          if (value.trim() && !disabled) onSubmit(e.metaKey || e.ctrlKey)
        }}
        className="block max-h-float-text min-h-float-line w-full resize-none overflow-y-auto bg-transparent px-3.5 pt-3 pb-1 text-sub text-ink outline-none placeholder:text-ink2"
      />
      <div data-float-row className="flex h-11 items-center gap-1.5 px-2 pb-1">
        {target}
        <div className="no-scrollbar flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">{tools}</div>
        {hint ? <div className="hidden shrink-0 items-center gap-1 text-meta text-ink2 @2xl/float:flex">{hint}</div> : null}
        {busy && onStop ? (
          <button
            type="button"
            aria-label={labels.stop}
            onClick={onStop}
            className="tap-target inline-flex size-7 shrink-0 cursor-default items-center justify-center rounded-md border border-input bg-panel text-ink hover:bg-muted"
          >
            <Square className="size-3" fill="currentColor" />
          </button>
        ) : (
          <button
            type="button"
            aria-label={labels.send}
            disabled={disabled || !value.trim()}
            onClick={(e) => onSubmit(e.metaKey || e.ctrlKey)}
            className="tap-target inline-flex size-7 shrink-0 cursor-default items-center justify-center rounded-md bg-ink text-bg hover:opacity-90 disabled:opacity-30"
          >
            <ArrowUp className="size-4" />
          </button>
        )}
      </div>
    </div>
  )
}

/** 떠 있는 입력 아래 줄의 「보낼 곳」 표시. `onClick` 이 없으면 글자만 */
export function FloatTarget({ children, className, ref, ...p }: React.ComponentProps<'button'>) {
  return (
    <button
      ref={ref}
      type="button"
      data-float-target
      className={cn(
        'inline-flex h-6 max-w-44 shrink-0 cursor-default items-center gap-1 rounded-sm bg-accent-soft px-2 text-meta font-medium text-ink [&_svg]:size-3.5 [&_svg]:shrink-0',
        'enabled:hover:bg-muted disabled:opacity-100',
        className,
      )}
      {...p}
    >
      {children}
    </button>
  )
}

/** 대화 입력칸. Enter 보내기, Shift+Enter 줄바꿈 (또는 ⌘Enter 만 보내기). */
export function Composer({
  value,
  onChange,
  onSubmit,
  onStop,
  busy,
  placeholder,
  tools,
  top,
  submitOn = 'enter',
  labels,
  disabled,
  className,
  minRows = 2,
  ref,
}: {
  value: string
  onChange: (v: string) => void
  onSubmit: () => void
  onStop?: () => void
  busy?: boolean
  placeholder?: string
  /** 왼쪽 아래 (모델 피커 등) */
  tools?: React.ReactNode
  /** 입력칸 위 (중복 경고 배너 등) */
  top?: React.ReactNode
  submitOn?: 'enter' | 'mod-enter'
  labels: { send: string; stop: string }
  disabled?: boolean
  className?: string
  minRows?: number
  ref?: React.Ref<HTMLTextAreaElement>
}) {
  return (
    <div className={cn('flex min-h-0 flex-col rounded-lg border border-input bg-panel focus-within:border-ring', className)}>
      {top ? <div className="flex min-h-0 flex-col px-2 pt-2">{top}</div> : null}
      <textarea
        ref={ref}
        value={value}
        rows={minRows}
        disabled={disabled}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
          const mod = e.metaKey || e.ctrlKey
          if ((submitOn === 'enter' && !e.shiftKey) || (submitOn === 'mod-enter' && mod)) {
            e.preventDefault()
            if (value.trim()) onSubmit()
          }
        }}
        className="block max-h-60 min-h-0 w-full shrink-0 resize-none bg-transparent px-3 pt-2.5 text-sub text-ink outline-none [field-sizing:content] placeholder:text-ink2"
      />
      <div className="flex shrink-0 items-center gap-2 px-2 pb-2">
        <div className="flex min-w-0 flex-1 items-center gap-1.5">{tools}</div>
        {busy && onStop ? (
          <button
            type="button"
            aria-label={labels.stop}
            onClick={onStop}
            className="tap-target inline-flex size-7 cursor-default items-center justify-center rounded-md border border-input bg-panel text-ink hover:bg-muted"
          >
            <Square className="size-3" fill="currentColor" />
          </button>
        ) : (
          <button
            type="button"
            aria-label={labels.send}
            disabled={disabled || !value.trim()}
            onClick={onSubmit}
            className="tap-target inline-flex size-7 cursor-default items-center justify-center rounded-md bg-ink text-bg hover:opacity-90 disabled:opacity-30"
          >
            <ArrowUp className="size-4" />
          </button>
        )}
      </div>
    </div>
  )
}

