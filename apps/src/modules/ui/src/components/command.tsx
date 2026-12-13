// cmdk 기반 명령 목록. ⌘K 검색 · 빠른 이동에 쓴다.
import * as DialogPrimitive from '@radix-ui/react-dialog'
import { Command as Cmdk } from 'cmdk'
import { Search } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'


export function Command({ className, ...p }: React.ComponentProps<typeof Cmdk>) {
  return <Cmdk className={cn('flex h-full w-full flex-col overflow-hidden bg-panel text-ink', className)} {...p} />
}

export function CommandInput({ className, trailing, ...p }: React.ComponentProps<typeof Cmdk.Input> & { trailing?: React.ReactNode }) {
  return (
    <div className="flex items-center gap-2 border-b border-line px-3">
      <Search aria-hidden className="size-4 shrink-0 text-ink2" />
      <Cmdk.Input
        className={cn('h-11 w-full bg-transparent text-body text-ink outline-none placeholder:text-ink2', className)}
        {...p}
      />
      {trailing}
    </div>
  )
}

export function CommandList({ className, ...p }: React.ComponentProps<typeof Cmdk.List>) {
  return <Cmdk.List className={cn('max-h-[420px] overflow-y-auto overscroll-contain p-1', className)} {...p} />
}

export function CommandEmpty(p: React.ComponentProps<typeof Cmdk.Empty>) {
  return <Cmdk.Empty className="px-3 py-8 text-center text-sub text-ink2" {...p} />
}

export function CommandGroup({ className, ...p }: React.ComponentProps<typeof Cmdk.Group>) {
  return (
    <Cmdk.Group
      className={cn(
        'py-1 [&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-meta [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-ink2',
        className,
      )}
      {...p}
    />
  )
}

export function CommandItem({
  className,
  icon,
  hint,
  meta,
  children,
  ...p
}: React.ComponentProps<typeof Cmdk.Item> & { icon?: React.ReactNode; hint?: React.ReactNode; meta?: React.ReactNode }) {
  return (
    <Cmdk.Item
      className={cn(
        'flex min-h-9 cursor-default items-center gap-2.5 rounded-md px-2 py-1.5 text-sub text-ink outline-none select-none',
        'data-[selected=true]:bg-hover data-[disabled=true]:opacity-50 [&_svg]:size-4 [&_svg]:text-ink2',
        className,
      )}
      {...p}
    >
      {icon}
      <span className="min-w-0 flex-1">
        <span className="block truncate">{children}</span>
        {hint ? <span className="block truncate text-meta text-ink2">{hint}</span> : null}
      </span>
      {meta ? <span className="shrink-0 text-meta text-ink2">{meta}</span> : null}
    </Cmdk.Item>
  )
}

export function CommandSeparator() {
  return <Cmdk.Separator className="my-1 h-px bg-line" />
}

/** 화면 위에 뜨는 명령 창 (⌘K) */
export function CommandDialog({
  open,
  onOpenChange,
  label,
  children,
  shouldFilter,
}: {
  open: boolean
  onOpenChange: (o: boolean) => void
  label: string
  children: React.ReactNode
  shouldFilter?: boolean
}) {
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-scrim" />
        <DialogPrimitive.Content className="fixed top-[12vh] left-1/2 z-50 w-[calc(100vw-48px)] max-w-[640px] -translate-x-1/2 overflow-hidden rounded-xl border border-line bg-panel shadow-pop">
          <DialogPrimitive.Title className="sr-only">{label}</DialogPrimitive.Title>
          <DialogPrimitive.Description className="sr-only">{label}</DialogPrimitive.Description>
          <Command label={label} shouldFilter={shouldFilter}>
            {children}
          </Command>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  )
}
