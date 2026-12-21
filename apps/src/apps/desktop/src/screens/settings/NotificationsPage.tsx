// 설정 → 알림: 종류마다 앱 알림(종 목록 · 토스트) · OS 알림 · tting 알림을 켜고 끈다. 방해 금지 시간에는 OS 알림만 막는다.
import { cn, Input, Switch } from '@tting-task-manager/ui'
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
  /** tting 에서 받은 알림은 되보내지 않는다 */
  tting?: string
}

const KINDS: KindRow[] = [
  { id: 'approval', label: 'settings.notifications.approval', hint: 'settings.notifications.approval_hint', app: 'notifications.approval.app', os: 'notifications.approval.os', tting: 'notifications.approval.tting' },
  { id: 'question', label: 'settings.notifications.question', hint: 'settings.notifications.question_hint', app: 'notifications.question.app', os: 'notifications.question.os', tting: 'notifications.question.tting' },
  { id: 'result', label: 'settings.notifications.result', hint: 'settings.notifications.result_hint', app: 'notifications.result.app', os: 'notifications.result.os', tting: 'notifications.result.tting' },
  { id: 'mail', label: 'settings.notifications.mail', hint: 'settings.notifications.mail_hint', app: 'notifications.mail.app', os: 'notifications.mail.os', tting: 'notifications.mail.tting' },
  { id: 'account', label: 'settings.notifications.account', hint: 'settings.notifications.account_hint', app: 'notifications.account.app', os: 'notifications.account.os', tting: 'notifications.account.tting' },
  { id: 'work', label: 'settings.notifications.work', hint: 'settings.notifications.work_hint', app: 'notifications.work.app', os: 'notifications.work.os', tting: 'notifications.work.tting' },
  { id: 'tting', label: 'settings.notifications.tting', hint: 'settings.notifications.tting_hint', app: 'notifications.tting.app', os: 'notifications.tting.os' },
  { id: 'system', label: 'settings.notifications.system', hint: 'settings.notifications.system_hint', app: 'notifications.system.app', os: 'notifications.system.os', tting: 'notifications.system.tting' },
]

const QUIET = { enabled: 'notifications.quiet.enabled', from: 'notifications.quiet.from', to: 'notifications.quiet.to' }
const TTING_TEXT = 'notifications.tting_text'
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
              <PlaceSwitch kind={t(k.label)} place={t('settings.notifications.app')} checked={n[k.id].app} disabled={busy} onChange={(v) => void set(k.app, v)} />
              <PlaceSwitch kind={t(k.label)} place={osLabel} checked={n[k.id].os} disabled={busy} onChange={(v) => void set(k.os, v)} />
              <div className={cn(!k.tting && 'invisible')}>
                <PlaceSwitch kind={t(k.label)} place={t('settings.notifications.to_tting')} checked={n[k.id].tting} disabled={busy} onChange={(v) => k.tting && void set(k.tting, v)} />
              </div>
            </div>
          </SettingsRow>
        ))}
      </SettingsSection>
      <SettingsSection title={t('settings.notifications.to_tting')} description={t('settings.notifications.to_tting_hint')}>
        <SettingsRow htmlFor="tting-text" label={t('settings.notifications.tting_text')} hint={t('settings.notifications.tting_text_hint')}>
          <Switch id="tting-text" checked={n.tting_text} disabled={busy} onCheckedChange={(v) => void set(TTING_TEXT, v)} />
        </SettingsRow>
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

function PlaceSwitch({ kind, place, checked, disabled, onChange }: { kind: string; place: string; checked: boolean; disabled: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="flex items-center gap-2 text-meta text-ink2">
      {place}
      <Switch checked={checked} disabled={disabled} onCheckedChange={onChange} aria-label={`${kind} · ${place}`} />
    </label>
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
