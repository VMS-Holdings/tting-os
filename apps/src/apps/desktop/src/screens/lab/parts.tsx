// 프롬프트/스킬 테스트의 작은 부품: 점수 · 목표까지의 거리 · 네 번의 점 그림.
import { cn } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { at } from './model'

/** 이 안이면 목표에 닿은 것으로 본다 */
const NEAR = 3

export function Score({ value, big }: { value: number; big?: boolean }) {
  return <span className={cn('font-semibold text-ink tabular-nums', big ? 'text-title' : 'text-sub')}>{value}</span>
}

export function Gap({ score, target }: { score: number; target: number }) {
  const t = useT()
  const d = score - target
  return (
    <span className={cn('text-meta whitespace-nowrap tabular-nums', Math.abs(d) <= NEAR ? 'text-ok' : 'text-ink2')}>
      {d === 0 ? t('lab.on_target') : t('lab.gap', { d: `${d > 0 ? '+' : '−'}${Math.abs(d)}` })}
    </span>
  )
}

/** 네 번의 점수와 목표 선 */
export function Strip({ scores, target, floor, label }: { scores: number[]; target: number; floor: number; label: string }) {
  return (
    <svg role="img" aria-label={label} className="h-4 w-full overflow-visible">
      <line x1="0" x2="100%" y1="50%" y2="50%" className="stroke-line" />
      <line x1={`${at(target, floor)}%`} x2={`${at(target, floor)}%`} y1="0" y2="100%" strokeWidth="2" strokeLinecap="round" className="stroke-accent" />
      {scores.map((s, i) => (
        <circle key={i} cx={`${at(s, floor)}%`} cy="50%" r="4" className="fill-ink stroke-bg" />
      ))}
    </svg>
  )
}
