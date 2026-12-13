// 고르기 모드(병합 등)에서 위쪽에 붙는 작업 띠: 설명 · 고른 수 · 버튼.
import * as React from 'react'
import { cn } from '../lib/cn'

export function ActionBar({
  label,
  count,
  children,
  className,
}: {
  label: React.ReactNode
  /** 고른 수 문구 */
  count?: React.ReactNode
  children?: React.ReactNode
  className?: string
}) {
  return (
    <div
      role="toolbar"
      className={cn('flex min-h-11 shrink-0 items-center gap-3 rounded-lg border border-accent bg-accent-soft px-3 py-1.5', className)}
    >
      <span aria-hidden className="size-2 shrink-0 rounded-full bg-accent" />
      <span className="min-w-0 flex-1 truncate text-sub text-ink">{label}</span>
      {count ? <span className="shrink-0 text-meta tabular-nums text-ink2">{count}</span> : null}
      <div className="flex shrink-0 items-center gap-1.5">{children}</div>
    </div>
  )
}
