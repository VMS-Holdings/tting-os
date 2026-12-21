// 글을 클립보드로 옮기고 토스트로 알린다
import { toast } from '@tting-task-manager/ui'
import { t } from '../i18n'

export async function copyText(text: string, done: { label?: string; description?: string } = {}): Promise<void> {
  try {
    await navigator.clipboard.writeText(text)
    toast(done.label ?? t('common.copied'), { level: 'ok', description: done.description })
  } catch {
    toast(t('common.copy_failed'), { level: 'error' })
  }
}
