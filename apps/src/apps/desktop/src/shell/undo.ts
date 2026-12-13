// 되돌리기 스택: 결정 작업 뒤 토스트의 Undo 버튼 또는 `z` 키
import { toast } from '@tting-os/ui'
import { call } from '../api'
import { t } from '../i18n'

interface UndoEntry {
  label: string
  undo: () => Promise<unknown> | void
}

const MAX_UNDO = 20
const stack: UndoEntry[] = []

/** 작업을 기록하고 되돌리기 토스트를 띄운다 */
function pushUndo(label: string, undo: UndoEntry['undo']): void {
  stack.push({ label, undo })
  if (stack.length > MAX_UNDO) stack.shift()
  toast(label, { level: 'ok', action: { label: `${t('common.undo')} (z)`, onClick: () => void undoLast() } })
}

/** 서버 app.undo 로 되돌리는 작업 (끝나면 after) */
export function pushUndoRef(label: string, ref: string, after?: () => void): void {
  pushUndo(label, () => call('app.undo', { ref }).then(after))
}

export async function undoLast(): Promise<boolean> {
  const e = stack.pop()
  if (!e) return false
  await e.undo()
  toast(t('common.undone'), { level: 'info' })
  return true
}
