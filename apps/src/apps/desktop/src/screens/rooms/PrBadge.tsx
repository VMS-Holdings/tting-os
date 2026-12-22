// Run 이 낸 PR 하나: `PR #49 · 머지됨`. 상태를 읽지 못했으면 번호만 보인다
import { Badge } from '@tting-task-manager/ui'
import type { PrState, RunPr } from '../../api-types'
import { useT } from '../../i18n'
import { prLabel } from './prs'

/** 아직 할 일이 남은 것(열림)만 도드라진다 */
const TONE: Record<PrState, 'accent' | 'outline' | 'neutral'> = { draft: 'outline', open: 'accent', merged: 'neutral', closed: 'neutral' }

export function PrBadge({ pr, bare }: { pr: RunPr; /** 번호 없이 상태만 (주소 옆) */ bare?: boolean }) {
  const t = useT()
  const text = [bare ? null : prLabel(pr.url), pr.state ? t(`chat.pr_${pr.state}`) : null].filter(Boolean).join(' · ')
  return (
    <Badge tone={pr.state ? TONE[pr.state] : 'outline'} title={pr.url} data-testid="pr-badge" data-state={pr.state ?? ''}>
      {text}
    </Badge>
  )
}
