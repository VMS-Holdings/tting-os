// Run 하나 지우기: 확인 창과 되돌리기
import { AlertDialog } from '@tting-task-manager/ui'
import type { Run } from '../../api-types'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { pushUndo } from '../../shell/undo'
import { runStops } from './run-state'
import { runTitle } from './runs'

export function DeleteRunDialog({ run, onClose, onDeleted }: { run: Run | null; onClose: () => void; onDeleted: (run: Run) => void }) {
  const t = useT()
  const remove = async (r: Run) => {
    if ((await act('runs.delete', { run: r.id })) === undefined) return
    onDeleted(r)
    pushUndo(t('common.deleted'), () => act('runs.undelete', { run: r.id }))
  }
  return (
    <AlertDialog
      open={!!run}
      onOpenChange={(o) => !o && onClose()}
      title={t('chat.delete_run_title')}
      description={run ? runTitle(run) : ''}
      confirmLabel={t('common.delete')}
      cancelLabel={t('common.cancel')}
      danger
      onConfirm={() => run && void remove(run)}
    >
      <p className="mt-2 text-sub text-ink">
        {run && runStops(run.state) ? `${t('chat.delete_run_live')} ` : ''}
        {t('chat.delete_run_body')}
      </p>
    </AlertDialog>
  )
}
