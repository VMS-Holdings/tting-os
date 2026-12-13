// 버튼과 기호 버튼. 변형: primary(ink 바탕) · secondary · ghost · accent(옅은 강조) · danger(위험 테두리) · link.
import { Slot } from '@radix-ui/react-slot'
import { cva, type VariantProps } from 'class-variance-authority'
import * as React from 'react'
import { cn } from '../lib/cn'
import { Tooltip } from './overlay'

const buttonVariants = cva(
  'inline-flex items-center justify-center gap-1.5 whitespace-nowrap font-medium transition-colors select-none ' +
    'disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0 cursor-default',
  {
    variants: {
      variant: {
        primary: 'bg-ink text-bg hover:opacity-90',
        secondary: 'border border-input bg-panel text-ink hover:bg-muted',
        ghost: 'text-ink2 hover:bg-hover hover:text-ink',
        accent: 'border border-accent bg-accent-soft text-ink hover:bg-selected',
        danger: 'border border-danger bg-panel text-ink hover:bg-danger-soft',
        link: 'text-ink underline decoration-accent underline-offset-4 hover:decoration-2 px-0 h-auto',
      },
      size: {
        sm: 'h-7 rounded-md px-2.5 text-meta',
        md: 'h-8 rounded-md px-3 text-sub',
        lg: 'h-9 rounded-md px-4 text-body',
      },
    },
    defaultVariants: { variant: 'secondary', size: 'md' },
  },
)

export interface ButtonProps extends React.ComponentProps<'button'>, VariantProps<typeof buttonVariants> {
  asChild?: boolean
}

export function Button({ className, variant, size, asChild = false, type, ...props }: ButtonProps) {
  const Comp = asChild ? Slot : 'button'
  return (
    <Comp
      type={asChild ? undefined : (type ?? 'button')}
      className={cn(buttonVariants({ variant, size }), variant === 'link' && 'h-auto px-0', className)}
      {...props}
    />
  )
}

const iconButtonVariants = cva(
  'tap-target inline-flex items-center justify-center rounded-md transition-colors cursor-default ' +
    'disabled:pointer-events-none disabled:opacity-50 [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        ghost: 'text-ink2 hover:bg-hover hover:text-ink',
        secondary: 'border border-input bg-panel text-ink hover:bg-muted',
        primary: 'bg-ink text-bg hover:opacity-90',
      },
      size: {
        sm: 'size-6 [&_svg]:size-3.5',
        md: 'size-7 [&_svg]:size-4',
        lg: 'size-8 [&_svg]:size-4',
      },
    },
    defaultVariants: { variant: 'ghost', size: 'md' },
  },
)

/** 기호 버튼. `label` 은 필수 — aria-label 과 툴팁으로 쓴다. */
export interface IconButtonProps extends Omit<React.ComponentProps<'button'>, 'aria-label'>, VariantProps<typeof iconButtonVariants> {
  label: string
  /** 툴팁 숨김 (메뉴 트리거 등) */
  noTooltip?: boolean
  pressed?: boolean
}

export function IconButton({ className, variant, size, label, noTooltip, pressed, type, ...props }: IconButtonProps) {
  const btn = (
    <button
      type={type ?? 'button'}
      aria-label={label}
      aria-pressed={pressed}
      className={cn(iconButtonVariants({ variant, size }), pressed && 'bg-selected text-ink', className)}
      {...props}
    />
  )
  if (noTooltip) return btn
  return <Tooltip content={label}>{btn}</Tooltip>
}
