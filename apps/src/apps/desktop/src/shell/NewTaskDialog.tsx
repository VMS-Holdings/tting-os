// 「새 할 일」을 스스로 받지 않는 화면에서 뜨는 작은 창. 오늘 화면 입력칸과 같은 부품이고, 만든 뒤에도 보던 화면에 그대로 있다.
import { Dialog, DialogContent, toast } from '@tting-os/ui'
import { useT } from '../i18n'
import { TaskComposer } from '../screens/today/TaskComposer'
import { go, taskRoute } from './nav'

export function NewTaskDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent title={t('shell.new_task')} closeLabel={t('common.close')} data-testid="new-task-dialog">
        <TaskComposer
          dialog
          autoFocus
          onCreated={(item, opened) => {
            onOpenChange(false)
            if (!opened) toast(t('tasks.created', { title: item.title ?? item.ref }), { level: 'ok', onClick: () => go(taskRoute(item.ref)) })
          }}
        />
      </DialogContent>
    </Dialog>
  )
}
