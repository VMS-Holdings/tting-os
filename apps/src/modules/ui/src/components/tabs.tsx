// 밑줄 탭(화면 머리 · 설정)과 세그먼트 탭(보기 전환).
import * as TabsPrimitive from '@radix-ui/react-tabs'
import * as React from 'react'
import { cn } from '../lib/cn'
import type { PaneDragProps } from '../lib/pane-drag'

export const Tabs = TabsPrimitive.Root

export function TabsContent({ className, ...p }: React.ComponentProps<typeof TabsPrimitive.Content>) {
  return <TabsPrimitive.Content className={cn('outline-none', className)} {...p} />
}

const TabsVariant = React.createContext<'underline' | 'segment'>('underline')

export function TabsList({
  className,
  variant = 'underline',
  ...p
}: React.ComponentProps<typeof TabsPrimitive.List> & { variant?: 'underline' | 'segment' }) {
  return (
    <TabsVariant.Provider value={variant}>
      <TabsPrimitive.List
        className={cn(
          variant === 'underline'
            ? 'flex items-center gap-4 border-b border-line'
            : 'inline-flex items-center gap-0.5 rounded-md border border-line bg-panel p-0.5',
          className,
        )}
        {...p}
      />
    </TabsVariant.Provider>
  )
}

export function TabsTrigger({ className, count, children, ...p }: React.ComponentProps<typeof TabsPrimitive.Trigger> & { count?: number }) {
  const variant = React.useContext(TabsVariant)
  return (
    <TabsPrimitive.Trigger
      className={cn(
        'tap-target inline-flex cursor-default items-center gap-1.5 font-medium whitespace-nowrap transition-colors focus-visible:-outline-offset-2 disabled:opacity-50 [&_svg]:size-4',
        variant === 'underline'
          ? '-mb-px h-9 border-b-2 border-transparent text-sub text-ink2 hover:text-ink data-[state=active]:border-ink data-[state=active]:text-ink'
          : 'h-6 rounded-sm px-2.5 text-meta text-ink2 hover:text-ink data-[state=active]:bg-selected data-[state=active]:text-ink',
        className,
      )}
      {...p}
    >
      {children}
      {count !== undefined ? <span className="text-meta tabular-nums text-ink2">{count}</span> : null}
    </TabsPrimitive.Trigger>
  )
}

/**
 * 끌어서 옆 칸으로 떼어 낼 수 있는 세그먼트 탭. 모양은 `TabsList variant="segment"` 와 같다.
 * 누르는 순간이 아니라 눌렀다 뗄 때 바뀐다: 끌기 시작이 탭을 바꾸면 떼어 내려던 것이 이 칸에 열린다.
 */
export function DragTabs({
  value,
  onChange,
  tabs,
  className,
  'aria-label': ariaLabel,
}: {
  value: string
  onChange: (v: string) => void
  tabs: { value: string; label: React.ReactNode; title?: string; testid?: string; drag?: PaneDragProps }[]
  className?: string
  'aria-label'?: string
}) {
  const move = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
    const at = tabs.findIndex((x) => x.value === value)
    if (!step || at < 0) return
    e.preventDefault()
    const next = tabs[(at + step + tabs.length) % tabs.length]!
    onChange(next.value)
    e.currentTarget.querySelector<HTMLElement>(`[data-tab="${CSS.escape(next.value)}"]`)?.focus()
  }
  return (
    <div role="tablist" aria-label={ariaLabel} onKeyDown={move} className={cn('inline-flex items-center gap-0.5 rounded-md border border-line bg-panel p-0.5', className)}>
      {tabs.map((x) => {
        const on = x.value === value
        return (
          <button
            key={x.value}
            type="button"
            role="tab"
            aria-selected={on}
            data-state={on ? 'active' : 'inactive'}
            data-tab={x.value}
            data-testid={x.testid}
            title={x.title}
            tabIndex={on ? 0 : -1}
            onClick={() => on || onChange(x.value)}
            className={cn(
              'tap-target inline-flex h-6 cursor-default items-center gap-1.5 rounded-sm px-2.5 text-meta font-medium whitespace-nowrap transition-colors focus-visible:-outline-offset-2 [&_svg]:size-4',
              on ? 'bg-selected text-ink' : 'text-ink2 hover:text-ink',
            )}
            {...x.drag}
          >
            {x.label}
          </button>
        )
      })}
    </div>
  )
}

/** Radix Tabs 없이 값만 바꾸는 세그먼트 (목록/보드 전환 등) */
export function Segmented<T extends string>({
  value,
  onChange,
  options,
  className,
  'aria-label': ariaLabel,
}: {
  value: T
  onChange: (v: T) => void
  options: { value: T; label: React.ReactNode; icon?: React.ReactNode }[]
  className?: string
  'aria-label'?: string
}) {
  return (
    <div role="radiogroup" aria-label={ariaLabel} className={cn('inline-flex items-center gap-0.5 rounded-md border border-line bg-panel p-0.5', className)}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={cn(
            'tap-target inline-flex h-6 cursor-default items-center gap-1.5 rounded-sm px-2.5 text-meta font-medium transition-colors [&_svg]:size-3.5',
            value === o.value ? 'bg-selected text-ink' : 'text-ink2 hover:text-ink',
          )}
        >
          {o.icon}
          {o.label}
        </button>
      ))}
    </div>
  )
}
