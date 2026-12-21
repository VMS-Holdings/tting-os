// 설정 → 연결의 카카오톡: 이 컴퓨터의 앱을 읽는 연결. 로그인 대신 macOS 허락과 카카오톡 상태를 본다.
import { Badge, Button, Dot, Spinner, Switch } from '@tting-task-manager/ui'
import * as React from 'react'
import type { AccountConnection, ConnectedAccount, KakaoTalkStatus } from '../../api-types'
import { type MsgKey, tKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import type { Way } from './ConnectDialog'
import { SettingsRow } from './parts'

const POLL_MS = 2000
/** `kakaotalk.status` 의 상태를 연결 목록의 상태로 */
const AS_CONNECTION: Record<KakaoTalkStatus['state'], AccountConnection['status']> = {
  ready: 'connected',
  no_permission: 'needs_permission',
  not_running: 'not_running',
  logged_out: 'logged_out',
  unsupported: 'unsupported',
}
const HINTS: Partial<Record<AccountConnection['status'], MsgKey>> = {
  needs_permission: 'settings.connections.accessibility_again',
  not_running: 'settings.connections.kakaotalk_open_hint',
  logged_out: 'settings.connections.kakaotalk_sign_in_hint',
}

export const isLocalApp = (c: AccountConnection) => c.method === 'local_app'
/** 지금 읽을 수 없으면 무엇을 하면 되는지 */
export const localHint = (c: AccountConnection): MsgKey | undefined => HINTS[c.status]

function OpenSettings({ pane, accent }: { pane: 'accessibility' | 'full_disk'; accent?: boolean }) {
  const t = useT()
  return (
    <Button size="sm" variant={accent ? 'accent' : 'secondary'} onClick={() => void act('kakaotalk.permit', { pane })}>
      {t('settings.connections.open_system_settings')}
    </Button>
  )
}

function OpenKakaoTalk() {
  const t = useT()
  return (
    <Button size="sm" variant="accent" onClick={() => void act('kakaotalk.launch', {})}>
      {t('settings.connections.open_kakaotalk')}
    </Button>
  )
}

/** 읽을 수 없게 된 까닭을 푸는 단추 */
export function LocalFix({ status }: { status: AccountConnection['status'] }) {
  if (status === 'needs_permission') return <OpenSettings pane="accessibility" accent />
  if (status === 'logged_out' || status === 'not_running') return <OpenKakaoTalk />
  return null
}

/** 「메신저」의 카카오톡 줄. 「연결」을 누르면 허락과 로그인을 확인하고, 다 되면 스스로 연결한다 */
export function KakaoTalkService({ way, connection, onConnected }: { way: Way; connection: AccountConnection | undefined; onConnected: () => void }) {
  const t = useT()
  const [asking, setAsking] = React.useState(false)
  const { data: status } = useLatest('kakaotalk.status', {}, { scopes: ['accounts'], pollMs: asking ? POLL_MS : undefined })
  const ready = status?.state === 'ready'
  const connecting = React.useRef(false)
  React.useEffect(() => {
    if (!asking || !ready || connecting.current) return
    connecting.current = true
    void act('accounts.connect', { provider: way.provider, setup: way.setup.id }).then((o) => {
      connecting.current = false
      setAsking(false)
      if (o) onConnected()
    })
  }, [asking, ready, way, onConnected])

  return (
    <SettingsRow
      data-service={way.provider}
      label={tKey(way.setup.name_key)}
      hint={connection ? t('settings.connections.on_this_computer', { name: connection.identity ?? connection.name }) : tKey(`settings.connections.desc.${way.provider}`)}
      below={asking && status ? <Steps status={status} name={tKey(way.setup.name_key)} /> : undefined}
    >
      {connection ? null : status?.state === 'unsupported' ? (
        <span className="text-meta text-ink2">{t('settings.connections.status_unsupported')}</span>
      ) : asking ? (
        <span className="flex items-center gap-1.5">
          <Spinner label={t('settings.connections.preparing')} className="size-3.5" />
          <span aria-hidden className="text-meta text-ink2">
            {t('settings.connections.preparing')}
          </span>
          <Button size="sm" variant="ghost" onClick={() => setAsking(false)}>
            {t('common.cancel')}
          </Button>
        </span>
      ) : (
        <Button size="sm" variant="secondary" disabled={!status} onClick={() => setAsking(true)}>
          {t('settings.connections.connect')}
        </Button>
      )}
    </SettingsRow>
  )
}

function Steps({ status: s, name }: { status: KakaoTalkStatus; name: string }) {
  const t = useT()
  const allowed = s.state !== 'no_permission'
  const app = HINTS[AS_CONNECTION[s.state]]
  return (
    <ul className="flex flex-col gap-3 rounded-md border border-line bg-bg px-3 py-2.5">
      <Step done={allowed} label={t('settings.connections.accessibility')} hint={t('settings.connections.accessibility_hint')}>
        {allowed ? null : <OpenSettings pane="accessibility" accent />}
      </Step>
      <Step done={s.notices} label={t('settings.connections.full_disk')} optional hint={t('settings.connections.full_disk_hint')}>
        {s.notices ? null : <OpenSettings pane="full_disk" />}
      </Step>
      <Step done={s.state === 'ready'} later={!allowed} label={name} hint={allowed && app ? t(app) : undefined}>
        {allowed ? <LocalFix status={AS_CONNECTION[s.state]} /> : null}
      </Step>
    </ul>
  )
}

function Step({ done, later, label, optional, hint, children }: { done: boolean; later?: boolean; label: string; optional?: boolean; hint?: string; children?: React.ReactNode }) {
  const t = useT()
  return (
    <li className="flex items-center gap-3" data-done={done}>
      <Dot tone={done ? 'ok' : optional || later ? 'idle' : 'warn'} />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex items-center gap-2 text-sub text-ink">
          {label}
          {optional ? <Badge tone="outline">{t('settings.connections.optional')}</Badge> : null}
        </span>
        {hint && !done ? <span className="text-meta text-ink2">{hint}</span> : null}
      </span>
      {children}
    </li>
  )
}

/** 연결된 카카오톡으로 하는 일: 읽는 길 · 방 열어 읽기 · 보내기 */
export function LocalLines({ connection: c, account: a, onWrite, onChanged }: { connection: AccountConnection; account: ConnectedAccount; onWrite: (on: boolean) => void; onChanged: () => void }) {
  const t = useT()
  const stale = c.status !== 'connected'
  const { data: status } = useLatest('kakaotalk.status', {}, { scopes: ['accounts'], pollMs: stale ? POLL_MS : undefined })
  const now = status && AS_CONNECTION[status.state]
  React.useEffect(() => {
    if (now && now !== c.status) onChanged()
  }, [now, c.status, onChanged])
  const openRooms = async (enabled: boolean) => {
    if (await act('kakaotalk.set_open_rooms', { account: a.name, enabled })) onChanged()
  }
  const rooms = `rooms-${a.name}`
  const write = `write-${a.name}`
  return (
    <div className="flex flex-col gap-1.5 text-meta text-ink2">
      <p>{t(status?.notices ? 'settings.connections.reads_rooms_notices' : 'settings.connections.reads_rooms')}</p>
      {status && !status.notices && !stale ? (
        <Line label={t('settings.connections.full_disk')} hint={t('settings.connections.full_disk_hint')}>
          <OpenSettings pane="full_disk" />
        </Line>
      ) : null}
      <Line htmlFor={rooms} label={t('settings.connections.open_rooms')} hint={t('settings.connections.open_rooms_hint')}>
        <Switch id={rooms} checked={a.open_rooms} disabled={stale} onCheckedChange={(on) => void openRooms(on)} />
      </Line>
      <Line htmlFor={write} label={t('settings.connections.cap.message_send')} hint={t('settings.connections.message_send_hint')}>
        <Switch id={write} checked={a.write} disabled={stale} onCheckedChange={onWrite} />
      </Line>
    </div>
  )
}

function Line({ label, hint, htmlFor, children }: { label: string; hint: string; htmlFor?: string; children: React.ReactNode }) {
  return (
    <div className="flex min-h-6 items-center justify-between gap-4">
      <span className="flex min-w-0 flex-wrap gap-x-2">
        <label htmlFor={htmlFor} className="text-ink">
          {label}
        </label>
        {hint}
      </span>
      {children}
    </div>
  )
}
