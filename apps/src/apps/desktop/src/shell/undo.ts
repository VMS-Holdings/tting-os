// 되돌리기 스택: 결정 작업 뒤 토스트의 Undo 버튼 또는 `z` 키
import { toast } from '@tting-task-manager/ui'
import { t } from '../i18n'
import { act } from './data'

interface UndoEntry {
  label: string
  /** 실패하면 act 가 토스트를 띄우고 undefined */
  undo: () => Promise<unknown>
}

const MAX_UNDO = 20
const stack: UndoEntry[] = []

/** 작업을 기록하고 되돌리기 토스트를 띄운다 */
export function pushUndo(label: string, undo: UndoEntry['undo']): void {
  stack.push({ label, undo })
  if (stack.length > MAX_UNDO) stack.shift()
  toast(label, { level: 'ok', action: { label: `${t('common.undo')} (z)`, onClick: () => void undoLast() } })
}

let refSink: ((label: string, ref: string) => void) | null = null

/** 보기 칸 안: 되돌리기 토스트 · `z` 는 셸 것을 쓴다 (`undo` 메시지) */
export function undoViaShell(sink: (label: string, ref: string) => void): void {
  refSink = sink
}

/** 서버 app.undo 로 되돌리는 작업 (끝나면 after) */
export function pushUndoRef(label: string, ref: string, after?: () => void): void {
  if (refSink) return refSink(label, ref)
  pushUndo(label, async () => {
    const r = await act('app.undo', { ref })
    if (r !== undefined) after?.()
    return r
  })
}

export async function undoLast(): Promise<boolean> {
  const e = stack.pop()
  if (!e) return false
  if ((await e.undo()) === undefined) return false
  toast(t('common.undone'), { level: 'info' })
  return true
}
