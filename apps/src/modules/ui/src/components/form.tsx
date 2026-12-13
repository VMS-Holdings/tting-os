// 입력 부품: 입력칸 · 여러 줄 · 라벨 묶음 · 고르기 · 스위치 · 체크.
import * as CheckboxPrimitive from '@radix-ui/react-checkbox'
import * as SelectPrimitive from '@radix-ui/react-select'
import * as SwitchPrimitive from '@radix-ui/react-switch'
import { Check, ChevronDown, Minus } from 'lucide-react'
import * as React from 'react'
import { cn } from '../lib/cn'

const fieldBase =
  'w-full rounded-md border border-input bg-panel text-ink placeholder:text-ink2 transition-colors ' +
  'outline-none focus-visible:border-ring focus-visible:outline-none disabled:opacity-50 ' +
  'aria-[invalid=true]:border-danger'


export interface InputProps extends Omit<React.ComponentProps<'input'>, 'size'> {
  size?: 'sm' | 'md'
  /** 왼쪽 아이콘 */
  icon?: React.ReactNode
  /** 오른쪽 꼬리 (단축키 힌트 등) */
  trailing?: React.ReactNode
}

export function Input({ className, size = 'md', icon, trailing, ...props }: InputProps) {
  const input = (
    <input
      className={cn(
        fieldBase,
        size === 'sm' ? 'h-7 px-2 text-meta' : 'h-8 px-2.5 text-sub',
        icon ? 'pl-8' : null,
        trailing ? 'pr-10' : null,
        className,
      )}
      {...props}
    />
  )
  if (!icon && !trailing) return input
  return (
    <div className="relative w-full">
      {icon ? (
        <span aria-hidden className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-ink2 [&_svg]:size-4">
          {icon}
        </span>
      ) : null}
      {input}
      {trailing ? <span className="absolute top-1/2 right-2 -translate-y-1/2">{trailing}</span> : null}
    </div>
  )
}


export function Textarea({ className, rows = 3, ...props }: React.ComponentProps<'textarea'>) {
  return <textarea rows={rows} className={cn(fieldBase, 'resize-none px-2.5 py-2 text-sub leading-normal', className)} {...props} />
}


export function Field({
  label,
  hint,
  error,
  htmlFor,
  children,
  className,
  inline,
}: {
  label: React.ReactNode
  hint?: React.ReactNode
  error?: React.ReactNode
  htmlFor?: string
  children: React.ReactNode
  className?: string
  /** 라벨 왼쪽, 컨트롤 오른쪽 (설정 행) */
  inline?: boolean
}) {
  if (inline) {
    return (
      <div className={cn('flex items-center justify-between gap-6 py-2.5', className)}>
        <div className="min-w-0">
          <label htmlFor={htmlFor} className="block text-sub font-medium text-ink">
            {label}
          </label>
          {hint ? <div className="mt-0.5 text-meta text-ink2">{hint}</div> : null}
          {error ? <ErrorText>{error}</ErrorText> : null}
        </div>
        <div className="shrink-0">{children}</div>
      </div>
    )
  }
  return (
    <div className={cn('flex flex-col gap-1.5', className)}>
      <label htmlFor={htmlFor} className="text-meta font-medium text-ink2">
        {label}
      </label>
      {children}
      {hint ? <div className="text-meta text-ink2">{hint}</div> : null}
      {error ? <ErrorText>{error}</ErrorText> : null}
    </div>
  )
}

function ErrorText({ children }: { children: React.ReactNode }) {
  return (
    <div role="alert" className="flex items-center gap-1.5 text-meta text-ink2">
      <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger" />
      {children}
    </div>
  )
}


export interface SelectOption {
  value: string
  label: React.ReactNode
  disabled?: boolean
  hint?: React.ReactNode
}

export interface SelectGroup {
  label?: React.ReactNode
  options: SelectOption[]
}

export function Select({
  value,
  onValueChange,
  options,
  groups,
  placeholder,
  size = 'md',
  disabled,
  className,
  id,
  'aria-label': ariaLabel,
}: {
  value?: string
  onValueChange?: (v: string) => void
  options?: SelectOption[]
  groups?: SelectGroup[]
  placeholder?: string
  size?: 'sm' | 'md'
  disabled?: boolean
  className?: string
  id?: string
  'aria-label'?: string
}) {
  const allGroups: SelectGroup[] = groups ?? [{ options: options ?? [] }]
  return (
    <SelectPrimitive.Root value={value} onValueChange={onValueChange} disabled={disabled}>
      <SelectPrimitive.Trigger
        id={id}
        aria-label={ariaLabel}
        className={cn(
          fieldBase,
          'inline-flex items-center justify-between gap-2 text-left',
          size === 'sm' ? 'h-7 px-2 text-meta' : 'h-8 px-2.5 text-sub',
          className,
        )}
      >
        <span className="min-w-0 truncate">
          <SelectPrimitive.Value placeholder={<span className="text-ink2">{placeholder}</span>} />
        </span>
        <SelectPrimitive.Icon className="text-ink2">
          <ChevronDown className="size-4" />
        </SelectPrimitive.Icon>
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={4}
          className="z-50 max-h-scroll min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-lg border border-line bg-panel text-ink shadow-pop"
        >
          <SelectPrimitive.Viewport className="p-1">
            {allGroups.map((g, gi) => (
              <SelectPrimitive.Group key={gi}>
                {gi > 0 ? <SelectPrimitive.Separator className="my-1 h-px bg-line" /> : null}
                {g.label ? (
                  <SelectPrimitive.Label className="px-2 py-1 text-meta text-ink2">{g.label}</SelectPrimitive.Label>
                ) : null}
                {g.options.map((o) => (
                  <SelectPrimitive.Item
                    key={o.value}
                    value={o.value}
                    disabled={o.disabled}
                    className="relative flex min-h-8 cursor-default items-center gap-2 rounded-md py-1 pr-2 pl-7 text-sub outline-none select-none data-[disabled]:opacity-50 data-[highlighted]:bg-hover"
                  >
                    <SelectPrimitive.ItemIndicator className="absolute left-2 inline-flex text-ink2">
                      <Check className="size-4" />
                    </SelectPrimitive.ItemIndicator>
                    <span className="min-w-0 flex-1">
                      <SelectPrimitive.ItemText>{o.label}</SelectPrimitive.ItemText>
                      {o.hint ? <span className="block text-meta text-ink2">{o.hint}</span> : null}
                    </span>
                  </SelectPrimitive.Item>
                ))}
              </SelectPrimitive.Group>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  )
}


export function Switch({ className, ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      className={cn(
        'tap-target inline-flex h-5 w-9 shrink-0 cursor-default items-center rounded-full border border-input p-0.5 transition-colors',
        'border-ink3 bg-muted data-[state=checked]:border-ink data-[state=checked]:bg-ink disabled:opacity-50',
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb className="block size-3.5 rounded-full bg-ink2 shadow-card transition-transform data-[state=checked]:translate-x-4 data-[state=checked]:bg-panel" />
    </SwitchPrimitive.Root>
  )
}


export function Checkbox({ className, ...props }: React.ComponentProps<typeof CheckboxPrimitive.Root>) {
  return (
    <CheckboxPrimitive.Root
      className={cn(
        'tap-target inline-flex size-4 shrink-0 cursor-default items-center justify-center rounded-[4px] border border-ink3 bg-panel',
        'data-[state=checked]:border-ink data-[state=checked]:bg-ink data-[state=checked]:text-bg',
        'data-[state=indeterminate]:border-ink data-[state=indeterminate]:bg-ink data-[state=indeterminate]:text-bg disabled:opacity-50',
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator>
        {props.checked === 'indeterminate' ? <Minus className="size-3" /> : <Check className="size-3" strokeWidth={3} />}
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  )
}
