// 「내 차례」의 메신저 메시지: 받는 곳과 글 전체를 보고 보내거나 지운다. 여기서 누르지 않으면 나가지 않는다.
// 보내기는 보기 칸(iframe)에 열지 않은 RPC 라 셸이 띄운다. 자리는 `#/today?key=<id>`.
import { Button, Dialog, DialogContent, ErrorLine, SkeletonList } from '@tting-task-manager/ui'
import * as React from 'react'
import { tKey, useT } from '../../i18n'
import { messengerOf } from '../../parts/turn'
import { act, useLatest } from '../../shell/data'

export function MessageDialog({ id, onClose }: { id: string; onClose: () => void }) {
  const t = useT()
  const [busy, setBusy] = React.useState(false)
  const turn = useLatest('app.my_turn', {}, { scopes: ['outputs'] })
  const i = turn.data?.items.find((x) => x.kind === 'message' && x.subject.endsWith(`:${id}`))
  const service = i ? tKey(`server.provider.${messengerOf(i)}`) : ''
  // 다른 곳에서 이미 보냈거나 지웠다
  const gone = !!turn.data && !i
  React.useEffect(() => {
    if (gone) onClose()
  }, [gone, onClose])
  const run = async (method: 'outputs.release' | 'outputs.cancel') => {
    setBusy(true)
    const r = await act(method, { id })
    setBusy(false)
    if (r !== undefined) onClose()
  }
  return (
    <Dialog open={!gone} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t(i?.uncertain ? 'today.turn_message' : 'today.turn_message_title', { service })}
        description={i ? t('today.turn_message_to', { room: i.detail ?? '' }) : undefined}
        closeLabel={t('common.close')}
        data-testid="waiting-message"
        footer={
          <>
            <Button variant="ghost" className="mr-auto" disabled={busy || !i} onClick={() => void run('outputs.cancel')}>
              {t('common.delete')}
            </Button>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            {i?.uncertain ? null : (
              <Button variant="primary" disabled={busy || !i} onClick={() => void run('outputs.release')}>
                {t('mail.send')}
              </Button>
            )}
          </>
        }
      >
        {turn.error ? <ErrorLine onRetry={turn.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine> : null}
        {!i && !turn.error ? <SkeletonList rows={2} /> : null}
        {i ? (
          <div className="flex flex-col gap-3 text-sub">
            <p className="select-text break-words whitespace-pre-wrap">{i.title}</p>
            {i.error ? <ErrorLine>{i.error.key ? tKey(i.error.key, i.error.vars) : i.error.message}</ErrorLine> : null}
            {i.uncertain ? <ErrorLine>{t('today.turn_message_uncertain', { service })}</ErrorLine> : null}
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  )
}
