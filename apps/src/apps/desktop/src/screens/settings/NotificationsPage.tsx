// 설정 → 알림: 종류마다 앱 알림(종 목록 · 토스트)과 OS 알림을 켜고 끈다. 방해 금지 시간에는 OS 알림만 막는다.
import { Input, Switch } from '@tting-os/ui'
import type { NoticeKind } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

interface KindRow {
  id: NoticeKind
  label: MsgKey
  hint: MsgKey
  app: string
  os: string
}

const KINDS: KindRow[] = [
  { id: 'approval', label: 'settings.notifications.approval', hint: 'settings.notifications.approval_hint', app: 'notifications.approval.app', os: 'notifications.approval.os' },
  { id: 'question', label: 'settings.notifications.question', hint: 'settings.notifications.question_hint', app: 'notifications.question.app', os: 'notifications.question.os' },
  { id: 'result', label: 'settings.notifications.result', hint: 'settings.notifications.result_hint', app: 'notifications.result.app', os: 'notifications.result.os' },
  { id: 'mail', label: 'settings.notifications.mail', hint: 'settings.notifications.mail_hint', app: 'notifications.mail.app', os: 'notifications.mail.os' },
  { id: 'account', label: 'settings.notifications.account', hint: 'settings.notifications.account_hint', app: 'notifications.account.app', os: 'notifications.account.os' },
  { id: 'work', label: 'settings.notifications.work', hint: 'settings.notifications.work_hint', app: 'notifications.work.app', os: 'notifications.work.os' },
  { id: 'system', label: 'settings.notifications.system', hint: 'settings.notifications.system_hint', app: 'notifications.system.app', os: 'notifications.system.os' },
]

const QUIET = { enabled: 'notifications.quiet.enabled', from: 'notifications.quiet.from', to: 'notifications.quiet.to' }
const OS_NAMES: [string, string][] = [
  ['macos', 'macOS'],
  ['windows', 'Windows'],
  ['linux', 'Linux'],
]

export function NotificationsPage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  if (!data) return null
  const n = data.notifications
  const os = OS_NAMES.find(([id]) => data.platform.startsWith(id))?.[1] ?? t('settings.notifications.this_computer')
  const osLabel = t('settings.notifications.os', { os })
  return (
    <SettingsPage title={t('settings.menu.notifications')} description={t('settings.notifications.description')}>
      <SettingsSection title={t('settings.notifications.kinds')}>
        {KINDS.map((k) => (
          <SettingsRow key={k.id} label={t(k.label)} hint={t(k.hint)} data-notice-kind={k.id}>
            <div className="flex shrink-0 items-center gap-5">
              <label className="flex items-center gap-2 text-meta text-ink2">
                {t('settings.notifications.app')}
                <Switch checked={n[k.id].app} disabled={busy} onCheckedChange={(v) => void set(k.app, v)} aria-label={`${t(k.label)} · ${t('settings.notifications.app')}`} />
              </label>
              <label className="flex items-center gap-2 text-meta text-ink2">
                {osLabel}
                <Switch checked={n[k.id].os} disabled={busy} onCheckedChange={(v) => void set(k.os, v)} aria-label={`${t(k.label)} · ${osLabel}`} />
              </label>
            </div>
          </SettingsRow>
        ))}
      </SettingsSection>
      <SettingsSection title={t('settings.notifications.quiet')}>
        <SettingsRow htmlFor="quiet-hours" label={t('settings.notifications.quiet')} hint={t('settings.notifications.quiet_hint', { os })}>
          <div className="flex shrink-0 items-center gap-3">
            <TimeField label={t('settings.notifications.quiet_from')} value={n.quiet.from} disabled={busy || !n.quiet.enabled} onChange={(v) => void set(QUIET.from, v)} />
            <TimeField label={t('settings.notifications.quiet_to')} value={n.quiet.to} disabled={busy || !n.quiet.enabled} onChange={(v) => void set(QUIET.to, v)} />
            <Switch id="quiet-hours" checked={n.quiet.enabled} disabled={busy} onCheckedChange={(v) => void set(QUIET.enabled, v)} />
          </div>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}

function TimeField({ label, value, disabled, onChange }: { label: string; value: string; disabled: boolean; onChange: (v: string) => void }) {
  return (
    <label className="flex items-center gap-2 text-meta text-ink2">
      {label}
      <Input size="sm" type="time" className="w-32" value={value} disabled={disabled} aria-label={label} onChange={(e) => e.target.value && onChange(e.target.value)} />
    </label>
  )
}
