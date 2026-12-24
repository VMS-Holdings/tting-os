// 오류 글 안의 「해결 시도하기」. 앱이 이름과 할 일을 걸어 두면 ErrorLine · 빨간 Banner · 오류 토스트에 저절로 붙고, 걸지 않은 곳에는 나오지 않는다.
import * as React from 'react'
import { cn } from '../lib/cn'

export interface ErrorHelp {
  label: string
  /** 화면에 보인 오류 글을 받는다 */
  onHelp: (text: string) => void
}

const ErrorHelpContext = React.createContext<ErrorHelp | null>(null)
export const ErrorHelpProvider = ErrorHelpContext.Provider

/** 오류 글은 가장 가까운 `data-error-box` 안의 `data-error-text` 에서 읽는다 (글이 노드여도 보이는 그대로) */
export function ErrorHelpLink({ className }: { className?: string }) {
  const help = React.useContext(ErrorHelpContext)
  if (!help) return null
  return (
    <button
      type="button"
      data-error-help
      onClick={(e) => {
        e.stopPropagation()
        const box = e.currentTarget.closest('[data-error-box]')
        const said = [...(box?.querySelectorAll('[data-error-text]') ?? [])].map((el) => el.textContent?.trim()).filter(Boolean)
        if (said.length) help.onHelp(said.join('\n'))
      }}
      className={cn('cursor-default text-meta font-medium whitespace-nowrap text-ink underline decoration-accent underline-offset-4', className)}
    >
      {help.label}
    </button>
  )
}
