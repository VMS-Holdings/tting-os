// Paradev 설정 화면 부품: 카드 하나에 행을 구분선으로 잇는다.
import * as React from 'react'
import { cn, toast } from '@tting-os/ui'
import { CallError } from '../../api'
import { t } from '../../i18n'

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

/** RPC 오류를 화면 언어로 보여 준다 (오류에 key 가 있으면 그 키로). */
export function showError(e: unknown) {
  if (e instanceof CallError) {
    toast(e.error.key ? t(e.error.key, e.error.vars) : t('common.state.error', { message: e.error.message }), { level: 'error' })
  } else {
    toast(t('common.state.error', { message: String(e) }), { level: 'error' })
  }
}
