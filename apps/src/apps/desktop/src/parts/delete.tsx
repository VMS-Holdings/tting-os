// 할 일 지우기: 확인 창이 함께 지워지는 것을 말하고, 지운 뒤 되돌리기를 띄운다
import { AlertDialog } from '@tting-task-manager/ui'
import * as React from 'react'
import { call } from '../api'
import type { Item } from '../api-types'
import { t, useT } from '../i18n'
import { runStops } from '../screens/rooms/run-state'
import { act } from '../shell/data'
import { pushUndoRef } from '../shell/undo'

const RUNS_MAX = 500

/** 할 일을 지우면 함께 지워지는 것. 없으면 빈 글 */
export async function deletedWith(ref: string): Promise<string> {
  try {
    const [rooms, runs] = await Promise.all([call('chat.rooms', { task: ref }), call('runs.list', { task: ref, limit: RUNS_MAX })])
    // 일반 대화로 시작한 대화는 일반 대화 목록에 남는다
    const chat = rooms.items.some((s) => !s.from_free && (s.turns > 0 || s.busy))
    const n = runs.items.length
    const live = runs.items.filter((r) => runStops(r.state)).length
    const what = chat && n ? t('tasks.delete_with_both', { n }) : n ? t('tasks.delete_with_runs', { n }) : chat ? t('tasks.delete_with_chat') : ''
    return live ? `${what} ${t('tasks.delete_with_live', { n: live })}` : what
  } catch {
    return t('tasks.delete_with_any')
  }
}

export function DeleteTaskDialog({ item, onClose, onDeleted }: { item: Pick<Item, 'ref' | 'title'> | null; onClose: () => void; onDeleted?: () => void }) {
  const t = useT()
  const [asked, setAsked] = React.useState<{ ref: string; text: string } | null>(null)
  const ref = item?.ref
  React.useEffect(() => {
    if (!ref) return setAsked(null)
    let on = true
    void deletedWith(ref).then((text) => on && setAsked({ ref, text }))
    return () => void (on = false)
  }, [ref])
  const text = asked && asked.ref === ref ? asked.text : ''
  const remove = async (ref: string) => {
    if ((await act('app.delete', { ref })) === undefined) return
    onDeleted?.()
    pushUndoRef(t('common.deleted'), ref)
  }
  return (
    <AlertDialog
      open={!!item}
      onOpenChange={(o) => !o && onClose()}
      title={t('tasks.delete_title')}
      description={item?.title ?? ''}
      confirmLabel={t('common.delete')}
      cancelLabel={t('common.cancel')}
      danger
      onConfirm={() => ref && void remove(ref)}
    >
      {text ? (
        <p data-testid="delete-with" className="mt-2 text-sub text-ink">
          {text}
        </p>
      ) : null}
    </AlertDialog>
  )
}
