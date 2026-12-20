// 하루치 기록 줄 (Notes · Members 공용). 누르면 그 할 일로
import { TimelineRow, type Tone } from '@tting-task-manager/ui'
import type { TimelineEntry, TimelineKind } from '../api-types'
import { hhmm, t } from '../i18n'
import { go, taskRoute } from '../shell/nav'

const KIND_TONE: Record<TimelineKind, Tone> = { created: 'ink', done: 'done', run: 'warn', chat: 'ink', memo: 'idle', review: 'ok' }

export function TimelineEntries({ entries, who }: { entries: TimelineEntry[]; who?: (handle: string) => string }) {
  return entries.map((e, i) => (
    <TimelineRow
      key={i}
      time={hhmm(e.at)}
      tone={KIND_TONE[e.kind] ?? 'idle'}
      title={e.title}
      meta={
        <span>
          {t(`notes.kind_${e.kind}`)}
          {who && e.person ? ` · ${who(e.person)}` : ''}
        </span>
      }
      last={i === entries.length - 1}
      onClick={e.ref ? () => go(taskRoute(e.ref!)) : undefined}
    />
  ))
}
