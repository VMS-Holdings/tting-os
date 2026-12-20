// AI 비서의 기본 캐릭터. 색은 테마 토큰을 따른다.
import { cn } from '@tting-task-manager/ui'
import type { AssistantMoodId } from '../api-types'

export function AssistantFace({ mood = 'idle', className }: { mood?: AssistantMoodId; className?: string }) {
  return (
    <svg viewBox="0 0 96 96" aria-hidden data-mood={mood} className={cn('overflow-visible transition-transform', mood === 'called' && '-rotate-6', className)}>
      <path d="M48 22V11" className="fill-none stroke-accent" strokeWidth="3" strokeLinecap="round" />
      <circle cx="48" cy="9" r="4.5" className="fill-accent" />
      <rect x="28" y="78" width="14" height="9" rx="4.5" className="fill-accent" />
      <rect x="54" y="78" width="14" height="9" rx="4.5" className="fill-accent" />
      <rect x="13" y="21" width="70" height="62" rx="27" className="fill-accent" />
      <rect x="24" y="33" width="48" height="35" rx="16" className="fill-panel" />
      <circle cx="38" cy={mood === 'think' ? 45 : 48} r="4.3" className="fill-ink" />
      <circle cx="58" cy={mood === 'think' ? 45 : 48} r="4.3" className="fill-ink" />
      {mood === 'speak' ? (
        <ellipse cx="48" cy="59" rx="4.5" ry="3.5" className="fill-ink" />
      ) : (
        <path d="M43 58q5 4 10 0" className="fill-none stroke-ink" strokeWidth="2.4" strokeLinecap="round" />
      )}
      {mood === 'listen' ? <path d="M7 40q-6 12 0 24M89 40q6 12 0 24" className="fill-none stroke-accent" strokeWidth="2.6" strokeLinecap="round" /> : null}
      {mood === 'called' ? (
        <text x="80" y="20" className="fill-ink text-title font-semibold">
          ?
        </text>
      ) : null}
    </svg>
  )
}
