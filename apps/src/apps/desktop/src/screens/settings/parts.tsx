// 설정 화면 부품: 페이지 머리, 행을 구분선으로 잇는 묶음, 복사할 수 있는 명령 한 줄.
import * as React from 'react'
import { cn, IconButton } from '@tting-os/ui'
import { Copy } from 'lucide-react'
import { t } from '../../i18n'
import { copyText } from '../../shell/clipboard'

export function SettingsPage({ title, description, children }: { title: string; description?: string; children: React.ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-page-form flex-col gap-6 px-6 py-8">
      <div className="flex flex-col gap-1">
        <h1 className="text-title font-semibold text-ink">{title}</h1>
        {description ? <p className="text-sub text-ink2">{description}</p> : null}
      </div>
      {children}
    </div>
  )
}

export function SettingsSection({ title, description, actions, children }: { title?: string; description?: string; actions?: React.ReactNode; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      {title || actions ? (
        <div className="flex items-end gap-3">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            {title ? <h2 className="text-sub font-medium text-ink2">{title}</h2> : null}
            {description ? <p className="text-meta text-ink2">{description}</p> : null}
          </div>
          {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
        </div>
      ) : null}
      <div className="divide-y divide-line rounded-xl border border-line bg-panel">{children}</div>
    </section>
  )
}

/** 왼쪽 이름 · 설명, 오른쪽 컨트롤. 칩 · 출력처럼 넓은 것은 below 로 행 아래에 */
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
} & { [data: `data-${string}`]: string }) {
  const head = (
    <div className={cn('flex items-center justify-between gap-4', !below && 'px-4 py-3', !below && className)}>
      {leading ? <div className="flex shrink-0 items-center">{leading}</div> : null}
      {label || hint ? (
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          {label ? (
            <label htmlFor={htmlFor} className="text-body text-ink">
              {label}
            </label>
          ) : null}
          {hint ? <div className="text-meta text-ink2">{hint}</div> : null}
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
    <div className={cn('flex flex-col gap-3 px-4 py-3', className)}>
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
      className={cn('cursor-default first:rounded-t-xl last:rounded-b-xl hover:bg-hover focus-visible:-outline-offset-2', selected && 'bg-selected')}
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

export function CopyButton({ text, label }: { text: string; label?: string }) {
  return (
    <IconButton size="sm" label={label ?? t('common.copy')} onClick={() => void copyText(text)}>
      <Copy />
    </IconButton>
  )
}

/** 고정폭 경로 · 명령 한 줄 + 복사 */
export function CodeLine({ text }: { text: string }) {
  return (
    <div className="flex min-w-0 items-center gap-1 rounded-md border border-line bg-hover py-0.5 pr-0.5 pl-2.5">
      <code className="min-w-0 flex-1 truncate font-mono text-meta text-ink">{text}</code>
      <CopyButton text={text} />
    </div>
  )
}
