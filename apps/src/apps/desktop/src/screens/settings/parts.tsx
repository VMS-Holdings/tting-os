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

export function SettingsSection({ title, children }: { title?: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      {title ? <h2 className="text-sub font-medium text-ink2">{title}</h2> : null}
      <div className="divide-y divide-line rounded-xl border border-line bg-panel">{children}</div>
    </section>
  )
}

export function SettingsRow({
  label,
  hint,
  children,
  className,
  htmlFor,
}: {
  label: string
  hint?: string
  children?: React.ReactNode
  className?: string
  htmlFor?: string
}) {
  return (
    <div className={cn('flex items-center justify-between gap-4 px-4 py-3', className)}>
      <div className="flex min-w-0 flex-col gap-0.5">
        <label htmlFor={htmlFor} className="text-body text-ink">
          {label}
        </label>
        {hint ? <p className="text-meta text-ink2">{hint}</p> : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  )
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
