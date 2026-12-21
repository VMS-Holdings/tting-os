// 설정 → 연결의 카카오톡 · Teams · LINE · WhatsApp · Apple 메시지: 이 컴퓨터의 앱을 읽는 연결. 로그인 대신 macOS 허락과 앱의 상태를 본다.
import { Badge, Button, Dot, Spinner, Switch } from '@tting-task-manager/ui'
import * as React from 'react'
import { fixtureMode, openUrl } from '../../api'
import type { AccountConnection, ConnectedAccount, LocalApp, LocalAppStatus } from '../../api-types'
import { type MsgKey, t as translate, tKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { StartCheck, type Way } from './ConnectDialog'
import { SettingsRow } from './parts'
import { TASK_RULES } from './TaskMcp'

const POLL_MS = 2000

type Pane = 'accessibility' | 'full_disk'
type Status = AccountConnection['status']

/** 앱마다 다른 것: 읽는 데 꼭 필요한 허락과 고를 수 있는 허락, 상태마다 할 일. 문구의 `{name}` 은 앱 이름이다 */
interface Spec {
  needs: { pane: Pane; hint: MsgKey }
  extra?: { pane: Pane; hint: MsgKey }
  hints: Partial<Record<Status, MsgKey>>
  reads: MsgKey
  /** 보낼 수 있는 앱에만 있다 */
  sendHint?: MsgKey
  download?: string
}
const DISK_AGAIN: MsgKey = 'settings.connections.full_disk_again'
const SPECS: Record<LocalApp, Spec> = {
  kakaotalk: {
    needs: { pane: 'accessibility', hint: 'settings.connections.accessibility_hint' },
    extra: { pane: 'full_disk', hint: 'settings.connections.full_disk_hint' },
    hints: {
      needs_permission: 'settings.connections.accessibility_again',
      not_running: 'settings.connections.kakaotalk_open_hint',
      logged_out: 'settings.connections.kakaotalk_sign_in_hint',
    },
    reads: 'settings.connections.reads_rooms',
    sendHint: 'settings.connections.message_send_hint',
  },
  teams: {
    needs: { pane: 'full_disk', hint: 'settings.connections.teams_full_disk_hint' },
    extra: { pane: 'accessibility', hint: 'settings.connections.teams_accessibility_hint' },
    hints: {
      needs_permission: DISK_AGAIN,
      not_running: 'settings.connections.teams_open_hint',
      logged_out: 'settings.connections.teams_sign_in_hint',
      not_installed: 'settings.connections.teams_install_hint',
    },
    reads: 'settings.connections.teams_reads',
    sendHint: 'settings.connections.teams_send_hint',
    download: 'https://www.microsoft.com/microsoft-teams/download-app',
  },
  line: {
    needs: { pane: 'full_disk', hint: 'settings.connections.line_full_disk_hint' },
    hints: { needs_permission: DISK_AGAIN, not_running: 'settings.connections.chats_open_hint', not_installed: 'settings.connections.chats_install_hint' },
    reads: 'settings.connections.line_reads',
    download: 'https://apps.apple.com/app/id539883307',
  },
  whatsapp: {
    needs: { pane: 'full_disk', hint: 'settings.connections.chats_full_disk_hint' },
    hints: {
      needs_permission: DISK_AGAIN,
      not_running: 'settings.connections.chats_open_hint',
      logged_out: 'settings.connections.chats_sign_in_hint',
      not_installed: 'settings.connections.chats_install_hint',
    },
    reads: 'settings.connections.chats_reads',
    download: 'https://www.whatsapp.com/download',
  },
  apple_messages: {
    needs: { pane: 'full_disk', hint: 'settings.connections.chats_full_disk_hint' },
    hints: { needs_permission: DISK_AGAIN, logged_out: 'settings.connections.apple_messages_sign_in_hint' },
    reads: 'settings.connections.apple_messages_reads',
  },
}
const PANES: Record<Pane, MsgKey> = { accessibility: 'settings.connections.accessibility', full_disk: 'settings.connections.full_disk' }

export const isLocalApp = (c: AccountConnection) => c.method === 'local_app'
const appOf = (provider: string) => provider as LocalApp
const nameOf = (app: LocalApp) => tKey(`server.provider.${app}`)
export const readsOnly = (c: AccountConnection) => isLocalApp(c) && !SPECS[appOf(c.provider)].sendHint
/** 지금 읽을 수 없으면 무엇을 하면 되는지 */
export function localHint(c: AccountConnection): string | undefined {
  const app = appOf(c.provider)
  const hint = isLocalApp(c) ? SPECS[app].hints[c.status] : undefined
  return hint && translate(hint, { name: nameOf(app) })
}

function OpenSettings({ app, pane, accent }: { app: LocalApp; pane: Pane; accent?: boolean }) {
  const t = useT()
  return (
    <Button size="sm" variant={accent ? 'accent' : 'secondary'} onClick={() => void act('local_app.permit', { app, pane })}>
      {t('settings.connections.open_system_settings')}
    </Button>
  )
}

/** 읽을 수 없게 된 까닭을 푸는 단추 */
export function LocalFix({ provider, status }: { provider: string; status: Status }) {
  const t = useT()
  const app = appOf(provider)
  const { needs, download } = SPECS[app]
  if (status === 'needs_permission') return <OpenSettings app={app} pane={needs.pane} accent />
  if (status === 'not_installed' && download)
    return (
      <Button size="sm" variant="accent" onClick={() => void (fixtureMode ? undefined : openUrl(download))}>
        {t('settings.connections.get_app')}
      </Button>
    )
  if (status === 'logged_out' || status === 'not_running')
    return (
      <Button size="sm" variant="accent" onClick={() => void act('local_app.launch', { app })}>
        {t('settings.connections.open_app', { name: nameOf(app) })}
      </Button>
    )
  return null
}

/** 「메신저」의 이 컴퓨터 앱 한 줄. 「연결」을 누르면 허락과 로그인을 확인할 것이 펼쳐지고, 다 되면 연결할 수 있다 */
export function LocalService({ way, connection, hint, inline, onConnected }: { way: Way; connection: AccountConnection | undefined; hint?: string; inline?: boolean; onConnected: () => void }) {
  const t = useT()
  const app = appOf(way.provider)
  const { sendHint } = SPECS[app]
  const rule = TASK_RULES[app]
  const [asking, setAsking] = React.useState(false)
  const { data: status } = useLatest('local_app.status', { app }, { scopes: ['accounts'], pollMs: asking ? POLL_MS : undefined })
  const [task, setTask] = React.useState(true)
  const [write, setWrite] = React.useState(true)
  const [busy, setBusy] = React.useState(false)
  const ready = status?.state === 'connected'
  const connect = async () => {
    setBusy(true)
    const o = await act('accounts.connect', { provider: way.provider, setup: way.setup.id, task, write: write && !!status?.sends })
    setBusy(false)
    if (!o) return
    setAsking(false)
    onConnected()
  }

  return (
    <SettingsRow
      inline={inline}
      data-service={way.provider}
      label={tKey(way.setup.name_key)}
      hint={connection ? t('settings.connections.on_this_computer', { name: connection.identity ?? connection.name }) : (hint ?? tKey(`settings.connections.desc.${way.provider}`))}
      below={
        asking && status ? (
          <div className="flex flex-col gap-3 rounded-md border border-line bg-bg px-3 py-2.5">
            <Steps app={app} status={status} name={tKey(way.setup.name_key)} />
            {rule ? (
              <div className="flex flex-col gap-2 border-t border-line pt-3">
                <StartCheck id={`${app}-task`} label={t('settings.connections.start_task')} hint={t(rule)} checked={task} onChange={setTask} />
                {status.sends && sendHint ? (
                  <StartCheck id={`${app}-write`} label={t('settings.connections.cap.message_send')} hint={t(sendHint)} checked={write} onChange={setWrite} />
                ) : null}
              </div>
            ) : null}
          </div>
        ) : undefined
      }
    >
      {connection ? null : status?.state === 'unsupported' ? (
        <span className="text-meta text-ink2">{t(app === 'teams' ? 'settings.connections.status_unsupported_teams' : 'settings.connections.status_unsupported')}</span>
      ) : asking ? (
        <span className="flex items-center gap-1.5">
          {ready ? null : (
            <>
              <Spinner label={t('settings.connections.preparing')} className="size-3.5" />
              <span aria-hidden className="text-meta text-ink2">
                {t('settings.connections.preparing')}
              </span>
            </>
          )}
          <Button size="sm" variant="ghost" onClick={() => setAsking(false)}>
            {t('common.cancel')}
          </Button>
          <Button size="sm" variant="primary" disabled={busy || !ready} onClick={() => void connect()}>
            {t('settings.connections.connect')}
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

function Steps({ app, status: s, name }: { app: LocalApp; status: LocalAppStatus; name: string }) {
  const t = useT()
  const { needs, extra, hints } = SPECS[app]
  const allowed = s.state !== 'needs_permission'
  const hint = hints[s.state]
  return (
    <ul className="flex flex-col gap-3">
      <Step done={allowed} label={t(PANES[needs.pane])} hint={t(needs.hint, { name })}>
        {allowed ? null : <OpenSettings app={app} pane={needs.pane} accent />}
      </Step>
      {s.sends && extra ? (
        <Step done={s[extra.pane]} label={t(PANES[extra.pane])} optional hint={t(extra.hint)}>
          {s[extra.pane] ? null : <OpenSettings app={app} pane={extra.pane} />}
        </Step>
      ) : null}
      <Step done={s.state === 'connected'} later={!allowed} label={name} hint={allowed && hint ? t(hint, { name }) : undefined}>
        {allowed ? <LocalFix provider={app} status={s.state} /> : null}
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

/** 연결된 앱으로 하는 일: 읽는 길 · 방 열어 읽기(카카오톡) · 보내기 */
export function LocalLines({ connection: c, account: a, onWrite, onChanged }: { connection: AccountConnection; account: ConnectedAccount; onWrite: (on: boolean) => void; onChanged: () => void }) {
  const t = useT()
  const app = appOf(c.provider)
  const { extra, reads, sendHint } = SPECS[app]
  const stale = c.status !== 'connected'
  const { data: status } = useLatest('local_app.status', { app }, { scopes: ['accounts'], pollMs: stale ? POLL_MS : undefined })
  const now = status?.state
  React.useEffect(() => {
    if (now && now !== c.status) onChanged()
  }, [now, c.status, onChanged])
  const openRooms = async (enabled: boolean) => {
    if (await act('kakaotalk.set_open_rooms', { account: a.name, enabled })) onChanged()
  }
  const kakaotalk = app === 'kakaotalk'
  const rooms = `rooms-${a.name}`
  const write = `write-${a.name}`
  return (
    <div className="flex flex-col gap-1.5 text-meta text-ink2">
      <p>{t(kakaotalk && status?.full_disk ? 'settings.connections.reads_rooms_notices' : reads)}</p>
      {extra && status?.sends && !status[extra.pane] && !stale && (kakaotalk || a.write) ? (
        <Line label={t(PANES[extra.pane])} hint={t(extra.hint)}>
          <OpenSettings app={app} pane={extra.pane} />
        </Line>
      ) : null}
      {kakaotalk ? (
        <Line htmlFor={rooms} label={t('settings.connections.open_rooms')} hint={t('settings.connections.open_rooms_hint')}>
          <Switch id={rooms} checked={a.open_rooms} disabled={stale} onCheckedChange={(on) => void openRooms(on)} />
        </Line>
      ) : null}
      {!sendHint || (status && !status.sends) ? null : (
        <Line htmlFor={write} label={t('settings.connections.cap.message_send')} hint={t(sendHint)}>
          <Switch id={write} checked={a.write} disabled={stale} onCheckedChange={onWrite} />
        </Line>
      )}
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
