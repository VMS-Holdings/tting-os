// 하루치 기록 줄 (Notes · Members 공용). 누르면 그 할 일로
import { TimelineRow, type Tone } from '@tting-os/ui'
import type { TimelineEntry } from '../api-types'
import { hhmm, type MsgKey, t } from '../i18n'
import { go, taskRoute } from '../shell/nav'

const KIND_TONE: Record<string, Tone> = { created: 'ink', done: 'ok', run: 'accent', chat: 'ink', memo: 'idle', review: 'warn' }

export function TimelineEntries({ entries, who }: { entries: TimelineEntry[]; who?: (handle: string) => string }) {
  return entries.map((e, i) => (
    <TimelineRow
      key={i}
      time={hhmm(e.at)}
      tone={KIND_TONE[e.kind] ?? 'idle'}
      title={e.title}
      meta={
        <span>
          {t(`notes.kind_${e.kind}` as MsgKey)}
          {who && e.person ? ` · ${who(e.person)}` : ''}
        </span>
      }
      last={i === entries.length - 1}
      onClick={e.ref ? () => go(taskRoute(e.ref!)) : undefined}
    />
  ))
}
