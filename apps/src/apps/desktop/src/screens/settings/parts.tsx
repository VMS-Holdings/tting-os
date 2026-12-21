// 설정 화면 부품: 페이지 머리, 행을 구분선으로 잇는 묶음.
import * as React from 'react'
import { cn, Section } from '@tting-task-manager/ui'

export function SettingsPage({ title, description, children }: { title: string; description?: string; children: React.ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-page-form flex-col gap-6 px-screen-x py-8">
      <div className="flex flex-col gap-1">
        <h1 className="text-title font-semibold text-ink">{title}</h1>
        {description ? <p className="text-sub text-ink2">{description}</p> : null}
      </div>
      {children}
    </div>
  )
}

export function SettingsSection({ title, description, actions, children }: { title?: string; description?: string; actions?: React.ReactNode; children: React.ReactNode }) {
  const rows = <div className="divide-y divide-line rounded-lg border border-line bg-panel">{children}</div>
  if (!title && !actions) return rows
  return (
    <Section title={title} actions={actions}>
      {description ? <p className="mb-2 text-meta text-ink2">{description}</p> : null}
      {rows}
    </Section>
  )
}

/** 왼쪽 이름 · 설명, 오른쪽 컨트롤. 칩 · 출력처럼 넓은 것은 below 로 행 아래에. `inline` 이면 설명을 이름 옆 한 줄에 둔다 */
export function SettingsRow({
  label,
  hint,
  leading,
  children,
  below,
  className,
  htmlFor,
  onClick,
  selected,
  inline,
  ...rest
}: {
  label?: React.ReactNode
  hint?: React.ReactNode
  leading?: React.ReactNode
  children?: React.ReactNode
  below?: React.ReactNode
  className?: string
  htmlFor?: string
  onClick?: () => void
  selected?: boolean
  inline?: boolean
} & { [data: `data-${string}`]: string }) {
  const head = (
    <div className={cn('flex items-center justify-between gap-x-4 gap-y-2', inline ? 'min-h-8' : 'flex-wrap', !below && (inline ? 'px-3 py-2' : 'px-4 py-3'), !below && className)}>
      {leading ? <div className="flex shrink-0 items-center">{leading}</div> : null}
      {label || hint ? (
        <div className={cn('flex min-w-40 flex-1', inline ? 'items-center gap-3' : 'flex-col gap-0.5')}>
          {label ? (
            <label htmlFor={htmlFor} className={inline ? 'w-36 shrink-0 truncate text-sub font-semibold text-ink' : 'text-body text-ink'}>
              {label}
            </label>
          ) : null}
          {hint ? <div title={inline && typeof hint === 'string' ? hint : undefined} className={cn('text-meta text-ink2', inline && 'min-w-0 truncate')}>{hint}</div> : null}
        </div>
      ) : null}
      {children ? (
        <div className="flex shrink-0 items-center gap-2" onClick={onClick ? (e) => e.stopPropagation() : undefined}>
          {children}
        </div>
      ) : null}
    </div>
  )
  const body = below ? (
    <div className={cn('flex flex-col gap-3', inline ? 'px-3 py-2' : 'px-4 py-3', className)}>
      {head}
      {below}
    </div>
  ) : (
    head
  )
  if (!onClick) return <div {...rest}>{body}</div>
  return (
    <div
      {...rest}
      role="button"
      tabIndex={0}
      className={cn('cursor-default first:rounded-t-lg last:rounded-b-lg hover:bg-hover focus-visible:-outline-offset-2', selected && 'bg-selected')}
      onClick={onClick}
      onKeyDown={(e) => {
        if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
          e.preventDefault()
          onClick()
        }
      }}
    >
      {body}
    </div>
  )
}

/** 행 대신 칸 전체를 쓰는 내용 (출력 · 빈 화면 · 불러오는 중) */
export function SettingsBlock({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn('px-4 py-3', className)}>{children}</div>
}
