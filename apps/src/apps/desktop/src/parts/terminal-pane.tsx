// 앱의 터미널을 그 자리에 붙인다. 터미널은 하나라서 한 번에 한 자리에만 둔다.
import { cn } from '@tting-task-manager/ui'
import * as React from 'react'
import { mountTerminal, themeTerminal } from '../shell/terminal'
import { useTheme } from '../shell/theme'

export function TerminalPane({ className }: { className?: string }) {
  const ref = React.useRef<HTMLDivElement>(null)
  const { theme } = useTheme()
  React.useEffect(() => mountTerminal(ref.current!), [])
  React.useEffect(themeTerminal, [theme])
  return (
    <div
      ref={ref}
      data-testid="terminal"
      className={cn('overflow-hidden', className)}
      // Esc · Ctrl+K 는 셸의 프로그램이 쓴다. 앱 단축키는 ⌘ 로만 받는다
      onKeyDown={(e) => !e.metaKey && e.stopPropagation()}
    />
  )
}
