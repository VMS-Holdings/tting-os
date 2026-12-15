// 연결 창: 붙는 길 고르기 → 준비 단계 → 값 → 이름 · 메모. 비밀은 넣기만 하고 다시 보여 주지 않는다.
import * as React from 'react'
import { Button, Dialog, DialogContent, Field, Input, Segmented, Switch, toast } from '@tting-os/ui'
import { ExternalLink } from 'lucide-react'
import { openUrl } from '../../api'
import type { AccountConnection, ConnectArgs, ConnectionProvider, ConnectionSetup, ConnectOutcome } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { act } from '../../shell/data'
import { CodeLine } from './parts'

const SERVER_EXAMPLE = 'https://caldav.example.com'
const IMAP_EXAMPLE = 'imap.example.com'
const SEND_EXAMPLE = 'smtp.example.com'
const NAME_MAX = 20
const NOTE_MAX = 200

/** connection 이 있으면 그 연결의 로그인만 새로 받는다 */
export interface ConnectTarget {
  provider: ConnectionProvider
  connection?: AccountConnection
}

export function ConnectDialog({
  target,
  redirectUri,
  onClose,
  onOutcome,
}: {
  target: ConnectTarget
  redirectUri: string
  onClose: () => void
  onOutcome: (o: ConnectOutcome) => void
}) {
  const t = useT()
  const { provider: p, connection } = target
  const [setupId, setSetupId] = React.useState(connection?.setup ?? p.setups[0]!.id)
  const setup = p.setups.find((s) => s.id === setupId) ?? p.setups[0]!
  const oauth = setup.auth === 'oauth'
  const [ownApp, setOwnApp] = React.useState(connection?.method === 'my_app')
  const useApp = oauth && (setup.needs_my_app || ownApp)
  const [clientId, setClientId] = React.useState(p.my_app?.client_id ?? '')
  const [username, setUsername] = React.useState(connection?.username ?? '')
  const [secret, setSecret] = React.useState('')
  const [server, setServer] = React.useState(connection?.accounts.find((a) => a.server && a.transport?.kind !== 'smtp')?.server ?? '')
  const [sendServer, setSendServer] = React.useState(connection?.accounts.find((a) => a.transport?.kind === 'smtp')?.server ?? '')
  const [name, setName] = React.useState(connection?.name ?? '')
  const [note, setNote] = React.useState(connection?.note ?? '')
  const [busy, setBusy] = React.useState(false)
  const provider = tKey(p.name_key)
  const ready =
    (useApp ? !!clientId.trim() : true) &&
    (oauth || !!secret.trim()) &&
    (setup.auth !== 'app_password' || !!username.trim()) &&
    (!setup.asks_server || !!server.trim())

  const submit = async () => {
    setBusy(true)
    const id = clientId.trim()
    if (useApp && (secret.trim() || id !== p.my_app?.client_id)) {
      const saved = await act('accounts.set_my_app', { provider: p.id, client_id: id, ...(secret.trim() ? { secret } : {}) })
      if (!saved) return setBusy(false)
    }
    const args: ConnectArgs = { provider: p.id, setup: setup.id }
    if (useApp) args.method = 'my_app'
    if (!oauth) args.secret = secret
    if (setup.auth === 'app_password') args.username = username.trim()
    if (setup.asks_server) args.server = server.trim()
    if (setup.asks_send_server && sendServer.trim()) args.send_server = sendServer.trim()
    if (connection) args.connection = connection.key
    if (name.trim()) args.name = name.trim()
    if (note.trim()) args.note = note.trim()
    const o = await act('accounts.connect', args)
    setBusy(false)
    if (!o) return
    if (o.kind === 'saved') toast(t('settings.connections.login_saved', { provider, identity: o.identity }), { level: 'ok' })
    onClose()
    onOutcome(o)
  }

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.connect_title', { provider })}
        description={tKey(`settings.connections.desc.${p.id}`)}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={busy || !ready} onClick={() => void submit()}>
              {oauth ? t('settings.connections.sign_in_browser') : t('settings.connections.login_save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-4">
          {p.setups.length > 1 && !connection ? (
            <div>
              <Segmented
                aria-label={t('settings.connections.setup')}
                value={setup.id}
                onChange={setSetupId}
                options={p.setups.map((s) => ({ value: s.id, label: t(SETUP_LABEL[s.auth]) }))}
              />
            </div>
          ) : null}
          <Blocked setup={setup} />
          {useApp || !oauth ? <Steps setup={setup} /> : null}
          {useApp ? (
            <>
              <div className="flex flex-col gap-1.5">
                <span className="text-meta font-medium text-ink2">{t('settings.connections.redirect_uri')}</span>
                <CodeLine text={redirectUri} />
              </div>
              <Field label={t('settings.connections.client_id')} htmlFor="connect-client-id">
                <Input id="connect-client-id" autoComplete="off" value={clientId} onChange={(e) => setClientId(e.target.value)} />
              </Field>
              <SecretField
                label={t('settings.connections.client_secret')}
                hint={p.my_app?.secret_set ? t('settings.connections.secret_set') : t('settings.connections.client_secret_hint')}
                value={secret}
                onChange={setSecret}
              />
            </>
          ) : null}
          {oauth && !setup.needs_my_app ? (
            <Field inline label={t('settings.connections.my_app')} hint={t('settings.connections.my_app_optional')} htmlFor="connect-own-app">
              <Switch id="connect-own-app" checked={ownApp} onCheckedChange={setOwnApp} />
            </Field>
          ) : null}
          {setup.asks_server ? (
            <Field label={t('settings.connections.server')} htmlFor="connect-server" hint={t('settings.connections.server_required_hint')}>
              <Input id="connect-server" autoComplete="off" value={server} onChange={(e) => setServer(e.target.value)} placeholder={setup.asks_send_server ? IMAP_EXAMPLE : SERVER_EXAMPLE} />
            </Field>
          ) : null}
          {setup.asks_send_server ? (
            <Field label={t('settings.connections.send_server')} htmlFor="connect-send-server" hint={t('settings.connections.send_server_hint')}>
              <Input id="connect-send-server" autoComplete="off" value={sendServer} onChange={(e) => setSendServer(e.target.value)} placeholder={SEND_EXAMPLE} />
            </Field>
          ) : null}
          {setup.auth === 'app_password' ? (
            <Field label={t('settings.connections.username')} htmlFor="connect-username">
              <Input id="connect-username" autoComplete="off" value={username} onChange={(e) => setUsername(e.target.value)} />
            </Field>
          ) : null}
          {setup.auth === 'oauth' ? null : (
            <SecretField
              label={t(SECRET_LABEL[setup.auth])}
              hint={connection ? t('settings.connections.secret_set') : t(setup.auth === 'secret_url' ? 'settings.connections.url_hint' : 'settings.connections.login_hint')}
              value={secret}
              onChange={setSecret}
            />
          )}
          {connection ? null : <NameFields name={name} note={note} onName={setName} onNote={setNote} />}
        </div>
      </DialogContent>
    </Dialog>
  )
}

const SETUP_LABEL = {
  oauth: 'settings.connections.setup_oauth',
  api_key: 'settings.connections.api_key',
  app_password: 'settings.connections.login_password',
  secret_url: 'settings.connections.setup_url',
} as const

const SECRET_LABEL = {
  api_key: 'settings.connections.api_key',
  app_password: 'settings.connections.password',
  secret_url: 'settings.connections.setup_url',
} as const

/** 이 길로는 되지 않는 일과 이유 */
function Blocked({ setup }: { setup: ConnectionSetup }) {
  if (setup.blocked.length === 0) return null
  return (
    <div className="flex flex-col gap-1">
      {setup.blocked.map((b) => (
        <p key={b.cap} className="text-sub text-ink2">
          {tKey(b.reason_key)}
        </p>
      ))}
    </div>
  )
}

function Steps({ setup }: { setup: ConnectionSetup }) {
  const t = useT()
  if (setup.steps.length === 0) return null
  return (
    <ol className="flex flex-col gap-2">
      {setup.steps.map((s, i) => (
        <li key={s.text_key} className="flex items-start gap-2.5">
          <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-selected text-meta font-medium text-ink">{i + 1}</span>
          <div className="flex min-w-0 flex-1 flex-col items-start gap-1.5">
            <p className="text-sub text-ink">{tKey(s.text_key)}</p>
            {s.url ? (
              <Button size="sm" onClick={() => void openUrl(s.url!)}>
                <ExternalLink />
                {t('settings.connections.my_app_open')}
              </Button>
            ) : null}
          </div>
        </li>
      ))}
    </ol>
  )
}

function SecretField({ label, hint, value, onChange }: { label: string; hint: string; value: string; onChange: (v: string) => void }) {
  return (
    <Field label={label} hint={hint} htmlFor="connect-secret">
      <Input id="connect-secret" type="password" autoComplete="off" value={value} onChange={(e) => onChange(e.target.value)} />
    </Field>
  )
}

export function NameFields({ name, note, onName, onNote }: { name: string; note: string; onName: (v: string) => void; onNote: (v: string) => void }) {
  const t = useT()
  return (
    <>
      <Field label={t('settings.connections.name')} hint={t('settings.connections.name_hint')} htmlFor="connect-name">
        <Input id="connect-name" autoComplete="off" maxLength={NAME_MAX} value={name} onChange={(e) => onName(e.target.value)} placeholder={t('settings.connections.name_example')} />
      </Field>
      <Field label={t('settings.connections.note')} hint={t('settings.connections.note_hint')} htmlFor="connect-note">
        <Input id="connect-note" autoComplete="off" maxLength={NOTE_MAX} value={note} onChange={(e) => onNote(e.target.value)} placeholder={t('settings.connections.note_example')} />
      </Field>
    </>
  )
}
