// sonner 토스트. 색은 토큰만, 상태는 점으로.
import * as React from 'react'
import { createPortal } from 'react-dom'
import { Toaster as Sonner, toast as sonnerToast } from 'sonner'
import { cn } from '../lib/cn'
import { usePortalContainer } from '../lib/mobile'

export function Toaster({ theme = 'light' }: { theme?: 'light' | 'dark' }) {
  return (
    <Sonner
      theme={theme}
      position="bottom-right"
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

export const MOBILE_TOASTER = 'mobile'

/** 폰 화면 토스트: 아래 가운데, 탭바 · 안전 영역 위. toast(.., { toasterId: MOBILE_TOASTER }) 로 띄운다 */
export function MobileToaster({
  theme = 'light',
  id = MOBILE_TOASTER,
  aboveTabBar = true,
}: {
  theme?: 'light' | 'dark'
  id?: string
  /** 탭바가 없는 화면이면 false */
  aboveTabBar?: boolean
}) {
  const container = usePortalContainer()
  const bottom = aboveTabBar ? 'calc(var(--spacing-tabbar) + var(--safe-bottom) + 8px)' : 'calc(var(--safe-bottom) + 12px)'
  const offset = { bottom, left: 'var(--spacing-gutter)', right: 'var(--spacing-gutter)' }
  const toaster = (
    <Sonner
      id={id}
      theme={theme}
      position="bottom-center"
      gap={8}
      visibleToasts={3}
      offset={offset}
      mobileOffset={offset}
      // sonner 의 --width 를 화면 너비에 맞춘다 (가로 여백 16 씩)
      style={{ '--width': 'calc(100% - 2 * var(--spacing-gutter))' } as React.CSSProperties}
      toastOptions={{
        unstyled: true,
        classNames: {
          toast: 'flex w-full items-center gap-2.5 rounded-xl border border-line bg-panel px-4 py-3 text-m-sub text-ink shadow-pop',
          title: 'min-w-0 flex-1 text-m-sub text-ink',
          description: 'text-m-meta text-ink2',
          actionButton: 'tap-target shrink-0 cursor-default px-1 text-m-sub font-semibold text-ink underline decoration-accent underline-offset-4',
          cancelButton: 'tap-target shrink-0 cursor-default px-1 text-m-sub text-ink2',
          icon: 'shrink-0',
        },
      }}
    />
  )
  return container ? createPortal(toaster, container) : toaster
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
  /** 띄울 Toaster (MobileToaster 면 MOBILE_TOASTER). 없으면 기본 Toaster */
  toasterId?: string
}

/** 토스트 띄우기. 되돌리기 토스트는 action 에 undo 를 준다. */
export function toast(text: React.ReactNode, opts: ToastOptions = {}): string | number {
  const level = opts.level ?? 'info'
  // 누르면 이동하는 알림은 글 자체를 버튼으로
  const body = opts.onClick ? (
    <button type="button" onClick={opts.onClick} className="cursor-default text-left text-ink underline-offset-4 hover:underline">
      {text}
    </button>
  ) : (
    text
  )
  return sonnerToast(body, {
    icon: <LevelDot level={level} />,
    description: opts.description,
    duration: opts.duration ?? (level === 'error' ? 8000 : 4000),
    action: opts.action ? { label: opts.action.label, onClick: opts.action.onClick } : undefined,
    toasterId: opts.toasterId,
  })
}

toast.dismiss = (id?: string | number) => sonnerToast.dismiss(id)
