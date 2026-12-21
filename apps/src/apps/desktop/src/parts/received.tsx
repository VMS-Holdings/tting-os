// Task MCP 로 받은 것: 할 일인지 정하는 단추 · 글 하나를 보는 창. 오늘의 「내 차례」와 연결 설정이 같이 쓴다.
import { Button, Dialog, DialogContent, ErrorLine, SkeletonList } from '@tting-task-manager/ui'
import * as React from 'react'
import { openUrl } from '../api'
import type { ReceivedItem } from '../api-types'
import { ago, type MsgKey, useT } from '../i18n'
import { act, useLatest } from '../shell/data'
import { go } from '../shell/nav'
import { sourceName } from './task'

const VERDICT: Record<ReceivedItem['verdict'], MsgKey> = {
  pending: 'tasks.received_pending',
  task: 'tasks.received_task',
  not_task: 'tasks.received_not_task',
  unsure: 'tasks.received_unsure',
}

const BY: Partial<Record<NonNullable<ReceivedItem['by']>, MsgKey>> = { me: 'tasks.received_by_me', thread: 'tasks.received_by_thread', digest: 'tasks.received_by_digest' }

const EVENT: Record<NonNullable<ReceivedItem['event']>, MsgKey> = {
  assigned: 'tasks.received_event_assigned',
  mentioned: 'tasks.received_event_mentioned',
  commented: 'tasks.received_event_commented',
  edited: 'tasks.received_event_edited',
}

/** 무슨 일로 왔고 누가 했나: `나를 부름` · `김하나` */
export function useSender(): (r: ReceivedItem) => (string | null)[] {
  const t = useT()
  return (r) => [r.event ? t(EVENT[r.event]) : null, r.from]
}

/** 원문을 여는 일. 메일은 앱의 메일 화면으로, 나머지는 브라우저로 */
export const openOriginal = (r: ReceivedItem): (() => void) | null =>
  r.origin?.kind === 'mail' ? () => go({ screen: 'mail', tab: 'received', key: r.origin!.key }) : r.url ? () => void openUrl(r.url!) : null

export function useVerdict(): (r: ReceivedItem) => string {
  const t = useT()
  return (r) => {
    const why = r.by === 'ai' ? r.reason : r.by && BY[r.by] ? t(BY[r.by]!) : null
    return [t(VERDICT[r.verdict]), why].filter(Boolean).join(' · ')
  }
}

export function DecideButtons({ id, verdict, onDecided }: { id: string; verdict: ReceivedItem['verdict']; onDecided: () => void }) {
  const t = useT()
  const [busy, setBusy] = React.useState(false)
  const decide = async (task: boolean) => {
    setBusy(true)
    const r = await act('task_mcp.decide', { id, task })
    setBusy(false)
    if (r) onDecided()
  }
  return (
    <>
      {verdict === 'task' ? null : (
        <Button size="sm" variant={verdict === 'unsure' ? 'primary' : 'secondary'} disabled={busy} onClick={() => void decide(true)}>
          {t('tasks.received_make_task')}
        </Button>
      )}
      {verdict === 'task' || verdict === 'unsure' ? (
        <Button size="sm" disabled={busy} onClick={() => void decide(false)}>
          {t('tasks.received_not_task')}
        </Button>
      ) : null}
    </>
  )
}

export function ReceivedDialog({ id, onClose, onDecided }: { id: string; onClose: () => void; onDecided: () => void }) {
  const t = useT()
  const verdict = useVerdict()
  const sender = useSender()
  const q = useLatest('task_mcp.received', { id })
  const r = q.data?.items[0]
  const original = r ? openOriginal(r) : null
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={r?.title ?? t('today.turn_intake')}
        description={r ? [sourceName(r.source), r.owner, ...sender(r), ago(r.at)].filter(Boolean).join(' · ') : undefined}
        closeLabel={t('common.close')}
        footer={
          r ? (
            <>
              {original ? (
                <Button variant="ghost" size="sm" className="mr-auto" onClick={original}>
                  {t('tasks.received_original')}
                </Button>
              ) : null}
              <DecideButtons id={r.id} verdict={r.verdict} onDecided={onDecided} />
            </>
          ) : undefined
        }
      >
        {q.error ? <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine> : null}
        {!r && !q.error ? <SkeletonList rows={3} /> : null}
        {r ? (
          <div className="flex flex-col gap-3 text-sub">
            <p className="select-text break-words whitespace-pre-wrap">{r.text ?? r.title}</p>
            <p className="text-meta text-ink2">{verdict(r)}</p>
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  )
}
