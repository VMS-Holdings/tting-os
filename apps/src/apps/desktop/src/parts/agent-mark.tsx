// 에이전트 표식: 에이전트마다 모양이 다른 기호 + 짧은 이름. 화면이 에이전트를 가리키는 곳은 모두 이것을 쓴다.
import { Tooltip, cn } from '@tting-os/ui'
import { Braces, type LucideIcon, Orbit, Sparkle, Telescope } from 'lucide-react'
import type { AgentProvider } from '../api-types'
import { AGENT_NAMES, inAgentOrder } from './agents'

const ICONS: Record<AgentProvider, LucideIcon> = { claude: Sparkle, agy: Orbit, codex: Braces, grok: Telescope }
const TONES: Record<AgentProvider, string> = { claude: 'text-accent', agy: 'text-task-done', codex: 'text-ink', grok: 'text-ink2' }

/** `chip` 은 테두리 안의 기호 + 이름, `plain` 은 이미 틀이 있는 곳(거르개 칩 · 칸 이름)에 놓는 기호 + 이름, `icon` 은 빽빽한 줄에 놓는 기호(이름은 툴팁) */
export function AgentMark({ agent, size = 'chip', className }: { agent: AgentProvider; size?: 'chip' | 'plain' | 'icon'; className?: string }) {
  const Icon = ICONS[agent]
  const name = AGENT_NAMES[agent]
  const icon = <Icon aria-hidden className={cn('size-3.5 shrink-0', TONES[agent])} />
  if (size === 'icon')
    return (
      <Tooltip content={name}>
        <span role="img" aria-label={name} data-agent={agent} className={cn('inline-flex size-5 shrink-0 items-center justify-center rounded-sm border border-line', className)}>
          {icon}
        </span>
      </Tooltip>
    )
  return (
    <span
      data-agent={agent}
      className={cn('inline-flex shrink-0 items-center gap-1 whitespace-nowrap', size === 'chip' && 'h-5 rounded-sm border border-line px-1.5 text-min font-medium text-ink2', className)}
    >
      {icon}
      {name}
    </span>
  )
}

export function AgentMarks({ agents, size, className }: { agents: Iterable<AgentProvider>; size?: 'chip' | 'icon'; className?: string }) {
  return (
    <span className={cn('inline-flex shrink-0 items-center gap-1', className)}>
      {inAgentOrder(agents).map((a) => (
        <AgentMark key={a} agent={a} size={size} />
      ))}
    </span>
  )
}
