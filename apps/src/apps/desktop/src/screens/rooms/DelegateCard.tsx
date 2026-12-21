// 일반 대화가 일을 맡긴 자리의 카드: 맡긴 대화마다 상태와 지금 하는 일, 「옆에 열기」
import { Button, Card, Dot, type PaneDragProps, Spinner } from '@tting-task-manager/ui'
import type { LiveItem, LiveKind, Message, Session } from '../../api-types'
import { localDay, useT } from '../../i18n'
import { changesLive } from '../../parts/live'
import { LiveBadge } from '../../parts/task'
import { workNow } from '../../parts/work'
import { useLatest, useServerEvent } from '../../shell/data'
import { stepOf } from './steps'

const TOOL = 'delegate'

/** 맡긴 단계(순번)마다 그 대화. 제목으로 찾고, 같은 제목이 여럿이면 뒤의 단계가 뒤에 만든 대화다 (앞 기록은 덜 읽었을 수 있다) */
export function delegatedBy(messages: Message[], children: Session[]): ReadonlyMap<number, Session> {
  const left = [...children].sort((a, b) => b.id.localeCompare(a.id))
  const out = new Map<number, Session>()
  for (const m of [...messages].reverse()) {
    if (stepOf(m).name !== TOOL) continue
    const tool = m.meta.tool as { input?: { title?: unknown }; isError?: boolean } | undefined
    const title = typeof tool?.input?.title === 'string' ? tool.input.title.trim() : ''
    if (!title || tool?.isError) continue
    // 긴 제목은 서버가 `…` 로 줄인다
    const at = left.findIndex((c) => c.title === title || (!!c.title?.endsWith('…') && title.startsWith(c.title.slice(0, -1))))
    if (at >= 0) out.set(m.seq, left.splice(at, 1)[0]!)
  }
  return out
}

/** 대화마다 지금 하는 일 (작업 현황과 같은 자료) */
export function useNow(active: boolean): (session: string) => LiveItem | undefined {
  const live = useLatest('app.live', { since: localDay() }, { active, skip: !active, scopes: ['chat', 'chat_files'] })
  useServerEvent((e) => changesLive(e) && live.reload())
  return (id) => live.data?.items.find((i) => i.session === id)
}

export function DelegateCard({
  items,
  live,
  now,
  isOpen,
  onOpen,
  dragOf,
}: {
  items: Session[]
  live: (session: string) => LiveKind | undefined
  now: (session: string) => LiveItem | undefined
  isOpen: (session: string) => boolean
  onOpen: (session: string) => void
  /** 줄을 끌어 칸에 놓으면 거기에 열린다 */
  dragOf?: (s: Session) => PaneDragProps
}) {
  const t = useT()
  return (
    <Card data-testid="delegate-card" className="mt-2 max-w-md overflow-hidden">
      <div className="border-b border-line px-3 py-2 text-sub font-semibold text-ink">{t('chat.delegated_title', { n: items.length })}</div>
      {items.map((s) => {
        const kind = live(s.id)
        const line = workNow(now(s.id))
        return (
          <div key={s.id} className="flex items-center gap-2.5 px-3 py-2 not-last:border-b not-last:border-line" {...dragOf?.(s)}>
            {kind === 'working' ? <Spinner className="size-3 border-input border-t-warn" label={t('tasks.live_working')} /> : <Dot tone={kind ? 'accent' : 'ok'} />}
            <div className="min-w-0 flex-1">
              <div className="truncate text-sub text-ink">
                {s.title}
                {s.role ? <span className="ml-1.5 text-meta text-ink2">{s.role}</span> : null}
              </div>
              {line ? <div className="truncate text-meta text-ink2">{line}</div> : null}
            </div>
            <LiveBadge kind={kind} />
            {isOpen(s.id) ? (
              <span className="shrink-0 text-meta text-ink2">{t('chat.opened_beside')}</span>
            ) : (
              <Button size="sm" onClick={() => onOpen(s.id)}>
                {t('chat.open_beside')}
              </Button>
            )}
          </div>
        )
      })}
    </Card>
  )
}
