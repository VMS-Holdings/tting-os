// 겹쳐 뜨는 부품: 툴팁 · 다이얼로그 · 확인 다이얼로그 · 메뉴 · 팝오버 (Radix).
import * as AlertPrimitive from '@radix-ui/react-alert-dialog'
import * as DialogPrimitive from '@radix-ui/react-dialog'
import * as MenuPrimitive from '@radix-ui/react-dropdown-menu'
import * as PopoverPrimitive from '@radix-ui/react-popover'
import * as TooltipPrimitive from '@radix-ui/react-tooltip'
import { Check, ChevronRight, X } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'

const surface = 'bg-panel text-ink border border-line shadow-pop'


export function TooltipProvider({ children }: { children: React.ReactNode }) {
  return (
    <TooltipPrimitive.Provider delayDuration={400} skipDelayDuration={200}>
      {children}
    </TooltipPrimitive.Provider>
  )
}

export function Tooltip({
  content,
  side = 'bottom',
  children,
}: {
  content: React.ReactNode
  side?: 'top' | 'bottom' | 'left' | 'right'
  children: React.ReactElement
}) {
  return (
    <TooltipPrimitive.Root>
      <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
      <TooltipPrimitive.Portal>
        <TooltipPrimitive.Content
          side={side}
          sideOffset={6}
          className={cn(surface, 'z-50 rounded-sm px-2 py-1 text-meta')}
        >
          {content}
        </TooltipPrimitive.Content>
      </TooltipPrimitive.Portal>
    </TooltipPrimitive.Root>
  )
}


export const Dialog = DialogPrimitive.Root
export const DialogTrigger = DialogPrimitive.Trigger
export const DialogClose = DialogPrimitive.Close

const overlayCls = 'fixed inset-0 z-50 bg-scrim'

export function DialogContent({
  className,
  title,
  description,
  closeLabel = 'Close',
  width = 'md',
  footer,
  children,
  ...props
}: Omit<React.ComponentProps<typeof DialogPrimitive.Content>, 'title'> & {
  title: React.ReactNode
  description?: React.ReactNode
  closeLabel?: string
  width?: 'sm' | 'md' | 'lg'
  footer?: React.ReactNode
}) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className={overlayCls} />
      <DialogPrimitive.Content
        className={cn(
          surface,
          'fixed top-1/2 left-1/2 z-50 flex max-h-[85vh] w-[calc(100vw-48px)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl',
          width === 'sm' && 'max-w-[400px]',
          width === 'md' && 'max-w-[560px]',
          width === 'lg' && 'max-w-[760px]',
          className,
        )}
        {...props}
      >
        <div className="flex items-start gap-3 px-5 pt-4 pb-3">
          <div className="min-w-0 flex-1">
            <DialogPrimitive.Title className="text-body font-semibold">{title}</DialogPrimitive.Title>
            {description ? (
              <DialogPrimitive.Description className="mt-0.5 text-sub text-ink2">{description}</DialogPrimitive.Description>
            ) : (
              <DialogPrimitive.Description className="sr-only">{title}</DialogPrimitive.Description>
            )}
          </div>
          <DialogPrimitive.Close
            aria-label={closeLabel}
            className="tap-target -mr-1 inline-flex size-7 items-center justify-center rounded-md text-ink2 hover:bg-hover hover:text-ink"
          >
            <X className="size-4" />
          </DialogPrimitive.Close>
        </div>
        <div className="min-h-0 flex-1 overflow-auto px-5 pb-4">{children}</div>
        {footer ? <div className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</div> : null}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  )
}


export function AlertDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel,
  cancelLabel = 'Cancel',
  danger,
  onConfirm,
  trigger,
}: {
  open?: boolean
  onOpenChange?: (open: boolean) => void
  title: React.ReactNode
  description?: React.ReactNode
  confirmLabel: string
  cancelLabel?: string
  danger?: boolean
  onConfirm: () => void
  trigger?: React.ReactElement
}) {
  return (
    <AlertPrimitive.Root open={open} onOpenChange={onOpenChange}>
      {trigger ? <AlertPrimitive.Trigger asChild>{trigger}</AlertPrimitive.Trigger> : null}
      <AlertPrimitive.Portal>
        <AlertPrimitive.Overlay className={overlayCls} />
        <AlertPrimitive.Content
          className={cn(
            surface,
            'fixed top-1/2 left-1/2 z-50 w-[calc(100vw-48px)] max-w-[420px] -translate-x-1/2 -translate-y-1/2 rounded-xl p-5',
          )}
        >
          <AlertPrimitive.Title className="text-body font-semibold">{title}</AlertPrimitive.Title>
          <AlertPrimitive.Description className={cn('mt-1 text-sub text-ink2', !description && 'sr-only')}>
            {description ?? title}
          </AlertPrimitive.Description>
          <div className="mt-4 flex justify-end gap-2">
            <AlertPrimitive.Cancel className="inline-flex h-8 items-center rounded-md border border-input bg-panel px-3 text-sub font-medium text-ink hover:bg-muted">
              {cancelLabel}
            </AlertPrimitive.Cancel>
            <AlertPrimitive.Action
              onClick={onConfirm}
              className={cn(
                'inline-flex h-8 items-center rounded-md px-3 text-sub font-medium',
                danger ? 'border border-danger bg-danger-soft text-ink hover:bg-selected' : 'bg-ink text-bg hover:opacity-90',
              )}
            >
              {confirmLabel}
            </AlertPrimitive.Action>
          </div>
        </AlertPrimitive.Content>
      </AlertPrimitive.Portal>
    </AlertPrimitive.Root>
  )
}


export const Menu = MenuPrimitive.Root
export const MenuTrigger = MenuPrimitive.Trigger
export const MenuSub = MenuPrimitive.Sub
export const MenuRadioGroup = MenuPrimitive.RadioGroup

const menuSurface = cn(surface, 'z-50 min-w-[180px] rounded-lg p-1')
const itemCls =
  'relative flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sub text-ink outline-none select-none ' +
  'data-[highlighted]:bg-hover data-[disabled]:opacity-50 [&_svg]:size-4 [&_svg]:text-ink2'

export function MenuContent({ className, sideOffset = 4, align = 'end', onClick, ...props }: React.ComponentProps<typeof MenuPrimitive.Content>) {
  return (
    <MenuPrimitive.Portal>
      <MenuPrimitive.Content
        sideOffset={sideOffset}
        align={align}
        // 카드 안 메뉴 클릭이 카드로 번지지 않게
        onClick={(e) => {
          e.stopPropagation()
          onClick?.(e)
        }}
        className={cn(menuSurface, className)}
        {...props}
      />
    </MenuPrimitive.Portal>
  )
}

export function MenuItem({
  className,
  danger,
  shortcut,
  children,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.Item> & { danger?: boolean; shortcut?: string }) {
  return (
    <MenuPrimitive.Item className={cn(itemCls, danger && '[&_svg]:text-danger', className)} {...props}>
      {danger ? <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger" /> : null}
      <span className="flex min-w-0 flex-1 items-center gap-2 whitespace-nowrap">{children}</span>
      {shortcut ? (
        <span aria-hidden className="font-mono text-min text-ink2">
          {shortcut}
        </span>
      ) : null}
    </MenuPrimitive.Item>
  )
}

export function MenuCheckboxItem({ className, children, ...props }: React.ComponentProps<typeof MenuPrimitive.CheckboxItem>) {
  return (
    <MenuPrimitive.CheckboxItem className={cn(itemCls, 'pl-7', className)} {...props}>
      <MenuPrimitive.ItemIndicator className="absolute left-2 inline-flex">
        <Check />
      </MenuPrimitive.ItemIndicator>
      {children}
    </MenuPrimitive.CheckboxItem>
  )
}

export function MenuRadioItem({ className, children, ...props }: React.ComponentProps<typeof MenuPrimitive.RadioItem>) {
  return (
    <MenuPrimitive.RadioItem className={cn(itemCls, 'pl-7', className)} {...props}>
      <MenuPrimitive.ItemIndicator className="absolute left-2 inline-flex">
        <Check />
      </MenuPrimitive.ItemIndicator>
      {children}
    </MenuPrimitive.RadioItem>
  )
}

export function MenuSubTrigger({ className, children, ...props }: React.ComponentProps<typeof MenuPrimitive.SubTrigger>) {
  return (
    <MenuPrimitive.SubTrigger className={cn(itemCls, 'data-[state=open]:bg-hover', className)} {...props}>
      <span className="flex-1">{children}</span>
      <ChevronRight />
    </MenuPrimitive.SubTrigger>
  )
}

export function MenuSubContent({ className, ...props }: React.ComponentProps<typeof MenuPrimitive.SubContent>) {
  return (
    <MenuPrimitive.Portal>
      <MenuPrimitive.SubContent className={cn(menuSurface, className)} {...props} />
    </MenuPrimitive.Portal>
  )
}

export function MenuSeparator() {
  return <MenuPrimitive.Separator className="my-1 h-px bg-line" />
}

export function MenuLabel({ children }: { children: React.ReactNode }) {
  return <MenuPrimitive.Label className="px-2 py-1 text-meta text-ink2">{children}</MenuPrimitive.Label>
}


export const Popover = PopoverPrimitive.Root
export const PopoverTrigger = PopoverPrimitive.Trigger
export function PopoverContent({ className, sideOffset = 6, align = 'start', ...props }: React.ComponentProps<typeof PopoverPrimitive.Content>) {
  return (
    <PopoverPrimitive.Portal>
      <PopoverPrimitive.Content
        sideOffset={sideOffset}
        align={align}
        className={cn(surface, 'z-50 rounded-lg p-3', className)}
        {...props}
      />
    </PopoverPrimitive.Portal>
  )
}
