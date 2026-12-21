// 앱을 처음 켤 때 사용 정보를 공개할지 묻는다. 고르기 전에는 아무것도 보내지 않고, 고른 것은 설정 → 일반에서 바꾼다.
import { AlertDialog } from '@tting-task-manager/ui'
import * as React from 'react'
import { useT } from '../i18n'
import { useSetter } from '../screens/settings/useSettings'

/** 저장하지 못하면 이만큼 물어본 뒤 이번에는 넘어간다. 다음에 켤 때 다시 묻는다 */
const TRIES = 2

export function UsageAsk({ onSkip }: { onSkip: () => void }) {
  const t = useT()
  const { busy, set } = useSetter()
  const tries = React.useRef(0)
  const choose = async (share: boolean) => {
    if (busy || (await set('telemetry.usage', share))) return
    if (++tries.current >= TRIES) onSkip()
  }
  const rows = [
    { label: t('shell.usage_ask_sent'), text: t('shell.usage_ask_sent_list') },
    { label: t('shell.usage_ask_kept'), text: t('shell.usage_ask_kept_list') },
  ]
  return (
    <AlertDialog
      open
      title={t('shell.usage_ask_title')}
      description={t('shell.usage_ask_body')}
      confirmLabel={t('shell.usage_ask_share')}
      cancelLabel={t('shell.usage_ask_private')}
      onConfirm={() => void choose(true)}
      onCancel={() => void choose(false)}
    >
      <dl data-testid="usage-ask" className="mt-3 flex flex-col gap-2 rounded-lg border border-line px-3 py-2.5 text-meta">
        {rows.map((r) => (
          <div key={r.label} className="flex flex-col gap-0.5">
            <dt className="font-medium text-ink">{r.label}</dt>
            <dd className="text-ink2">{r.text}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-3 text-meta text-ink2">{t('shell.usage_ask_change')}</p>
    </AlertDialog>
  )
}
