// 오른쪽에서 미끄러져 나오는 시트: 머리 + 내용 + 바닥.
import * as DialogPrimitive from '@radix-ui/react-dialog'
import { X } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'

export const Sheet = DialogPrimitive.Root

export function SheetContent({
  className,
  title,
  description,
  actions,
  footer,
  closeLabel = 'Close',
  width = 'md',
  children,
  ...props
}: Omit<React.ComponentProps<typeof DialogPrimitive.Content>, 'title'> & {
  title: React.ReactNode
  description?: React.ReactNode
  /** 머리 오른쪽 (모델 피커 등) */
  actions?: React.ReactNode
  footer?: React.ReactNode
  closeLabel?: string
  width?: 'md' | 'lg'
}) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-scrim" />
      <DialogPrimitive.Content
        className={cn(
          'fixed top-0 right-0 bottom-0 z-50 flex w-[calc(100vw-48px)] flex-col border-l border-line bg-panel text-ink shadow-pop outline-none',
          width === 'md' ? 'max-w-[480px]' : 'max-w-[680px]',
          className,
        )}
        {...props}
      >
        <div className="flex shrink-0 items-start gap-3 border-b border-line px-4 py-3">
          <div className="min-w-0 flex-1">
            <DialogPrimitive.Title className="truncate text-body font-semibold">{title}</DialogPrimitive.Title>
            <DialogPrimitive.Description className={cn('mt-0.5 truncate text-meta text-ink2', !description && 'sr-only')}>
              {description ?? title}
            </DialogPrimitive.Description>
          </div>
          {actions ? <div className="flex shrink-0 items-center gap-1.5">{actions}</div> : null}
          <DialogPrimitive.Close
            aria-label={closeLabel}
            className="tap-target -mr-1 inline-flex size-7 shrink-0 items-center justify-center rounded-md text-ink2 hover:bg-hover hover:text-ink"
          >
            <X className="size-4" />
          </DialogPrimitive.Close>
        </div>
        <div className="flex min-h-0 flex-1 flex-col">{children}</div>
        {footer ? <div className="shrink-0 border-t border-line p-3">{footer}</div> : null}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  )
}
