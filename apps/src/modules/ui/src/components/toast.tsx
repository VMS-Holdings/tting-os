// sonner 토스트. 색은 토큰만, 상태는 점으로.
import * as React from 'react'
import { Toaster as Sonner, toast as sonnerToast } from 'sonner'
import { cn } from '../lib/cn'
import { ErrorHelpLink } from './error-help'

/** `--float-top`(떠 있는 입력의 윗변까지의 높이)이 있으면 그 위에 띄운다: 토스트가 입력을 가리지 않는다 */
export function Toaster({ theme = 'light' }: { theme?: 'light' | 'dark' }) {
  return (
    <Sonner
      theme={theme}
      position="bottom-right"
      offset={{ bottom: 'calc(var(--float-top, 0px) + 24px)' }}
      gap={8}
      visibleToasts={4}
      toastOptions={{
        unstyled: true,
        classNames: {
          toast:
            'flex w-[360px] items-center gap-2.5 rounded-lg border border-line bg-panel px-3.5 py-2.5 text-sub text-ink shadow-pop',
          title: 'min-w-0 flex-1 text-sub text-ink',
          description: 'text-meta text-ink2',
          actionButton:
            'shrink-0 cursor-default rounded-md border border-input bg-panel px-2 py-0.5 text-meta font-medium text-ink hover:bg-muted',
          cancelButton: 'shrink-0 cursor-default px-1 text-meta text-ink2 hover:text-ink',
          icon: 'shrink-0',
        },
      }}
    />
  )
}

export type ToastLevel = 'info' | 'ok' | 'warn' | 'error'

function LevelDot({ level }: { level: ToastLevel }) {
  return (
    <span
      aria-hidden
      className={cn(
        'inline-block size-2 rounded-full',
        level === 'ok' && 'bg-ok',
        level === 'warn' && 'bg-warn',
        level === 'error' && 'bg-danger',
        level === 'info' && 'bg-ink2',
      )}
    />
  )
}

export interface ToastOptions {
  level?: ToastLevel
  description?: React.ReactNode
  action?: { label: string; onClick: () => void }
  onClick?: () => void
  duration?: number
}

type ToastSink = (text: string, level: ToastLevel) => void
let sink: ToastSink | null = null

/** 글자만 있는 토스트를 다른 곳(플러그인 칸 → 셸)으로 보낸다. 누를 수 있는 토스트는 여기서 그린다 */
export function sendToastsTo(s: ToastSink | null): void {
  sink = s
}

/** 토스트 띄우기. 되돌리기 토스트는 action 에 undo 를 준다. */
export function toast(text: React.ReactNode, opts: ToastOptions = {}): string | number {
  const level = opts.level ?? 'info'
  if (sink && typeof text === 'string' && !opts.onClick && !opts.action && !opts.description) {
    sink(text, level)
    return ''
  }
  // 누르면 이동하는 알림은 글 자체를 버튼으로
  const said = opts.onClick ? (
    <button type="button" onClick={opts.onClick} className="cursor-default text-left text-ink underline-offset-4 hover:underline">
      {text}
    </button>
  ) : (
    text
  )
  const failed = level === 'error'
  const body = failed ? (
    <span data-error-box>
      <span data-error-text>{said}</span>
      {opts.description ? (
        <span data-error-text className="block text-meta text-ink2">
          {opts.description}
        </span>
      ) : null}{' '}
      <ErrorHelpLink />
    </span>
  ) : (
    said
  )
  return sonnerToast(body, {
    icon: <LevelDot level={level} />,
    description: failed ? undefined : opts.description,
    duration: opts.duration ?? (failed ? 8000 : 4000),
    action: opts.action ? { label: opts.action.label, onClick: opts.action.onClick } : undefined,
  })
}

toast.dismiss = (id?: string | number) => sonnerToast.dismiss(id)
