// 앱이 꺼져 끊긴 답 아래의 카드: 다시 답 받기 · 그대로 두기. 스스로 이어 가기를 거듭해도 끝나지 않은 답에만 남는다.
import { Button, Card } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import type { SessionView } from './useSession'

export function InterruptedCard({ session, view }: { session: string; view: Pick<SessionView, 'reload' | 'setBusy'> }) {
  const t = useT()
  const again = async () => {
    view.setBusy(true)
    if (!(await act('chat.resume', { session }))) view.setBusy(false)
    view.reload()
  }
  return (
    <Card data-testid="interrupted-card" className="flex max-w-md flex-col gap-2.5 px-3.5 py-3">
      <div>
        <div className="text-sub font-semibold text-ink">{t('chat.cut_title')}</div>
        <p className="mt-0.5 text-meta text-ink2">{t('chat.cut_body')}</p>
      </div>
      <div className="flex gap-1.5">
        <Button size="sm" variant="primary" onClick={() => void again()}>
          {t('chat.cut_again')}
        </Button>
        <Button size="sm" onClick={() => void act('chat.leave_interrupted', { session }).then(view.reload)}>
          {t('chat.cut_leave')}
        </Button>
      </div>
    </Card>
  )
}
