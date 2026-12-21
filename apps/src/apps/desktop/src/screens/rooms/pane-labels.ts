import type { PaneLabels } from '@tting-task-manager/ui'
import { useT } from '../../i18n'

export function usePaneLabels(): PaneLabels {
  const t = useT()
  return { resize: t('chat.resize'), insert: t('chat.pane_drop_here'), swap: t('chat.pane_drop_swap'), open: t('chat.pane_drop_open'), moving: t('chat.pane_dragging') }
}
