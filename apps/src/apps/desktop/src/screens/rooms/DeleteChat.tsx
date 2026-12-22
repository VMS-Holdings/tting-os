// 대화 하나 지우기: 확인 창. 방 머리와 일반 대화 목록이 같이 쓴다
import { AlertDialog } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { act } from '../../shell/data'

export function DeleteChatDialog({ chat, onClose, onDeleted }: { chat: { id: string; title: string } | null; onClose: () => void; onDeleted: (id: string) => void }) {
  const t = useT()
  const remove = async (id: string) => {
    if ((await act('chat.delete', { session: id })) !== undefined) onDeleted(id)
  }
  return (
    <AlertDialog
      open={!!chat}
      onOpenChange={(o) => !o && onClose()}
      title={t('chat.delete_room')}
      description={chat?.title ?? ''}
      confirmLabel={t('common.delete')}
      cancelLabel={t('common.cancel')}
      danger
      onConfirm={() => chat && void remove(chat.id)}
    />
  )
}
