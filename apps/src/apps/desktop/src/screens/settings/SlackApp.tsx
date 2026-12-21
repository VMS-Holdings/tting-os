// 설정 → 연결의 Slack: 내 워크스페이스에 만든 앱의 Client ID 로 로그인한다. 앱 만들기 페이지는 설정이 채워진 채 열린다.
import { Field, Input } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { type GuideStep, ServiceGuide } from './ServiceGuide'

const CLIENT_ID_EXAMPLE = '1234567890123.1234567890123'
/** 서버도 같은 모양만 받는다 (`accounts/src/slack.rs`) */
export const isClientId = (v: string) => /^\d{8,}\.\d{8,}$/.test(v.trim())

const steps = (url: string | null): GuideStep[] => [
  { text: 'settings.connections.step.slack_create', shots: ['create', 'install', 'allow'], open: url ? { label: 'settings.connections.slack_new_app', url } : undefined },
  { text: 'settings.connections.step.slack_copy', shots: ['ready', 'client-id'] },
  { text: 'settings.connections.step.slack_paste', shots: [] },
]

export function SlackApp({ url, value, onChange }: { url: string | null; value: string; onChange: (v: string) => void }) {
  const t = useT()
  return (
    <div className="flex flex-col gap-4">
      <ServiceGuide doc="slack" intro="settings.connections.slack_intro" steps={steps(url)} />
      <Field label={t('settings.connections.client_id')} hint={t('settings.connections.client_id_hint')} htmlFor="connect-client-id">
        <Input id="connect-client-id" autoComplete="off" spellCheck={false} value={value} onChange={(e) => onChange(e.target.value)} placeholder={CLIENT_ID_EXAMPLE} />
      </Field>
    </div>
  )
}
