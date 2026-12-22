// 글 부품: 고르기 칸 · 복사용 글 상자 · 점 목록 · 제자리 고치기.
import * as React from 'react'
import { cn } from '../lib/cn'
import { Dot, type Tone } from './basics'

/** 둘 중 하나 고르기 (지식 충돌 등) */

export function ChoiceTile({
  value,
  caption,
  selected,
  wrap,
  className,
  ...p
}: Omit<React.ComponentProps<'button'>, 'value'> & {
  value: React.ReactNode
  /** 출처 · 날짜 */
  caption?: React.ReactNode
  selected?: boolean
  /** 값이 문장이면 세 줄까지 보인다 */
  wrap?: boolean
}) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      className={cn(
        'flex min-w-0 cursor-default flex-col items-start rounded-md border px-2.5 py-1.5 text-left transition-colors',
        'hover:border-ring hover:bg-hover disabled:opacity-50',
        selected ? 'border-ink bg-selected' : 'border-line',
        className,
      )}
      {...p}
    >
      <span className={cn('w-full text-sub text-ink', wrap ? 'line-clamp-3 break-words' : 'truncate')}>{value}</span>
      {caption ? <span className="mt-0.5 w-full truncate text-meta text-ink2">{caption}</span> : null}
    </button>
  )
}

/** 복사용 글 상자 (스크럼 · Slack 글). 줄바꿈 그대로 보이고, editable 이면 그 자리에서 고친다 */

/** Slack 글(`*굵게*`)을 화면에서는 굵은 글자로 보여 준다. 복사하는 글은 그대로 둔다 */
function SlackText({ text }: { text: string }) {
  const parts = text.split(/(\*[^*\n]+\*)/g)
  return (
    <>
      {parts.map((p, i) =>
        /^\*[^*\n]+\*$/.test(p) ? (
          <strong key={i} className="font-semibold">
            {p.slice(1, -1)}
          </strong>
        ) : (
          <React.Fragment key={i}>{p}</React.Fragment>
        ),
      )}
    </>
  )
}

export function CopyBlock({
  text,
  empty,
  actions,
  maxHeight = 240,
  className,
  editable,
  onTextChange,
  label,
  placeholder,
  status,
}: {
  text: string | null | undefined
  /** 글이 없을 때 */
  empty?: React.ReactNode
  actions?: React.ReactNode
  maxHeight?: number
  className?: string
  /** 고칠 수 있는 글 상자 (저장은 부르는 쪽이 onTextChange 로) */
  editable?: boolean
  onTextChange?: (v: string) => void
  /** 고치기 칸 aria-label */
  label?: string
  placeholder?: string
  /** 아래 띠 왼쪽 (저장됨 · 저장 중) */
  status?: React.ReactNode
}) {
  const rows = Math.max(4, (text ?? '').split('\n').length + 1)
  const [editing, setEditing] = React.useState(false)
  const showPreview = editable && !editing && !!text
  return (
    <div className={cn('flex flex-col rounded-lg border border-line bg-panel', editable && 'focus-within:border-ring', className)}>
      {showPreview ? (
        <button
          type="button"
          aria-label={label}
          onClick={() => setEditing(true)}
          className="cursor-text overflow-auto rounded-t-lg px-3 py-2.5 text-left text-sub whitespace-pre-wrap text-ink"
          style={{ maxHeight }}
        >
          <SlackText text={text} />
        </button>
      ) : editable ? (
        <textarea
          autoFocus={editing}
          onBlur={() => setEditing(false)}
          aria-label={label}
          value={text ?? ''}
          placeholder={placeholder}
          rows={rows}
          spellCheck={false}
          onChange={(e) => onTextChange?.(e.target.value)}
          onKeyDown={(e) => e.stopPropagation()}
          className="w-full resize-none overflow-auto rounded-t-lg bg-transparent px-3 py-2.5 font-sans text-sub leading-normal text-ink outline-none placeholder:text-ink2"
          style={{ maxHeight }}
        />
      ) : text ? (
        <pre className="overflow-auto px-3 py-2.5 font-sans text-sub whitespace-pre-wrap text-ink" style={{ maxHeight }}>
          <SlackText text={text} />
        </pre>
      ) : (
        <div className="px-3 py-6 text-center text-sub text-ink2">{empty}</div>
      )}
      {actions || status ? (
        <div className="flex items-center justify-end gap-1.5 border-t border-line px-2 py-1.5">
          {status ? <span className="mr-auto pl-1 text-meta text-ink2">{status}</span> : null}
          {actions}
        </div>
      ) : null}
    </div>
  )
}

export function BulletList({ lines, tone, className }: { lines: React.ReactNode[]; tone?: Tone; className?: string }) {
  return (
    <ul className={cn('flex flex-col gap-1.5', className)}>
      {lines.map((l, i) => (
        <li key={i} className="flex gap-2.5 text-sub text-ink">
          {tone ? (
            <Dot tone={tone} className="mt-1.5" />
          ) : (
            <span aria-hidden className="mt-2 size-1 shrink-0 rounded-full bg-ink2" />
          )}
          <span className="min-w-0">{l}</span>
        </li>
      ))}
    </ul>
  )
}

/** 제자리 고치기: Enter 저장 · Esc 취소 */

export function InlineEdit({
  value,
  editing,
  onSave,
  onCancel,
  label,
  className,
}: {
  value: string
  editing: boolean
  onSave: (v: string) => void
  onCancel: () => void
  /** 입력칸 aria-label */
  label: string
  className?: string
}) {
  const [draft, setDraft] = React.useState(value)
  const ref = React.useRef<HTMLInputElement>(null)
  React.useEffect(() => {
    if (editing) {
      setDraft(value)
      requestAnimationFrame(() => ref.current?.select())
    }
  }, [editing, value])
  if (!editing) return <span className={cn('min-w-0 text-sub text-ink', className)}>{value}</span>
  return (
    <input
      ref={ref}
      aria-label={label}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation()
        if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
          e.preventDefault()
          const v = draft.trim()
          if (v && v !== value) onSave(v)
          else onCancel()
        } else if (e.key === 'Escape') {
          e.preventDefault()
          onCancel()
        }
      }}
      onBlur={onCancel}
      className={cn(
        'h-7 w-full min-w-0 rounded-md border border-ring bg-panel px-2 text-sub text-ink outline-none',
        className,
      )}
    />
  )
}
