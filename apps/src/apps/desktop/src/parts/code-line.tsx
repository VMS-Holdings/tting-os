// 복사할 수 있는 명령 · 주소 한 줄과 그 단추.
import { IconButton } from '@tting-task-manager/ui'
import { Copy } from 'lucide-react'
import { t } from '../i18n'
import { copyText } from '../shell/clipboard'

export function CopyButton({ text, label }: { text: string; label?: string }) {
  return (
    <IconButton size="sm" label={label ?? t('common.copy')} onClick={() => void copyText(text)}>
      <Copy />
    </IconButton>
  )
}

/** 고정폭 경로 · 명령 한 줄 + 복사 */
export function CodeLine({ text }: { text: string }) {
  return (
    <div className="flex min-w-0 items-center gap-1 rounded-md border border-line bg-hover py-0.5 pr-0.5 pl-2.5">
      <code className="min-w-0 flex-1 truncate font-mono text-meta text-ink">{text}</code>
      <CopyButton text={text} />
    </div>
  )
}
