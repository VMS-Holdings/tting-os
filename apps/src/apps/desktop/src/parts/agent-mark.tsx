// 에이전트 표식: 앱이 쓰는 제공자 표식(사용량 고리와 같은 것) + 짧은 이름. 화면이 에이전트를 가리키는 곳은 모두 이것을 쓴다.
import { ProviderMark, Tooltip, cn } from '@tting-task-manager/ui'
import type { AgentProvider } from '../api-types'
import { AGENT_NAMES, inAgentOrder, isAgent } from './agents'

/** `chip` 은 테두리 안의 기호 + 이름, `plain` 은 이미 틀이 있는 곳(거르개 칩 · 칸 이름)에 놓는 기호 + 이름, `icon` 은 빽빽한 줄에 놓는 기호(이름은 툴팁) */
export function AgentMark({ agent, size = 'chip', className }: { agent: AgentProvider; size?: 'chip' | 'plain' | 'icon'; className?: string }) {
  const name = AGENT_NAMES[agent]
  const icon = <ProviderMark provider={agent} name={name} className="size-3.5" />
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

/** 사용 기록의 에이전트: 앱이 모르는 AI 는 표식 없이 이름만 */
export function AgentLabel({ agent, size }: { agent: string; size?: 'chip' | 'plain' }) {
  if (isAgent(agent)) return <AgentMark agent={agent} size={size} />
  return (
    <span data-agent={agent} title={agent} className={cn('max-w-32 truncate', size !== 'plain' && 'text-min font-medium text-ink2')}>
      {agent}
    </span>
  )
}

/** 이보다 많으면 이름까지 적을 자리가 없어 기호만 놓는다 */
const NAMED_MARKS = 3

export function AgentMarks({ agents, size, className }: { agents: Iterable<AgentProvider>; size?: 'chip' | 'icon'; className?: string }) {
  const list = inAgentOrder(agents)
  return (
    <span className={cn('inline-flex shrink-0 items-center gap-1', className)}>
      {list.map((a) => (
        <AgentMark key={a} agent={a} size={size ?? (list.length > NAMED_MARKS ? 'icon' : 'chip')} />
      ))}
    </span>
  )
}
