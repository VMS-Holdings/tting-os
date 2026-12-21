// 연결 창: 준비 단계 → 값 → 이름 · 메모. 메일은 주소로 서비스를 알아보고 서버를 채운다. 비밀은 넣기만 하고 다시 보여 주지 않는다.
import * as React from 'react'
import { Button, Checkbox, cn, Dialog, DialogContent, Field, Input, Select, toast } from '@tting-task-manager/ui'
import { ExternalLink } from 'lucide-react'
import { openUrl } from '../../api'
import type { AccountConnection, Cap, ConnectArgs, ConnectionProvider, ConnectionSetup, ConnectOutcome, SetupStep } from '../../api-types'
import { getLang, tKey, useT } from '../../i18n'
import { LoginStarting } from '../../parts/login-wait'
import { act } from '../../shell/data'
import { FigmaToken } from './FigmaToken'
import { isClientId, SlackApp } from './SlackApp'
import { TASK_RULES } from './TaskMcp'

const SERVER_EXAMPLE = 'https://caldav.example.com'
const IMAP_EXAMPLE = 'imap.example.com:993'
const SEND_EXAMPLE = 'smtp.example.com:465'
const OTHER_MAIL = 'imap'
const GH_INSTALL: SetupStep = { text_key: 'settings.connections.step.gh_install', url: 'https://cli.github.com' }
const NAME_MAX = 20
// 단계 문구가 말하는 서비스 화면. 파일 이름은 `<단계>.<언어>.png` 이고 2배로 찍었다
const SHOTS = import.meta.glob('./shots/*.png', { query: '?url', import: 'default', eager: true }) as Record<string, string>
const SHOT_WIDTH = 410
const NOTE_MAX = 200
export const WRITE_CAPS: readonly Cap[] = ['write', 'mail_send', 'cal_write']
/** 쓰기가 한 가지 일뿐인 서비스는 그 일로 부른다 */
const ONLY_WRITE: Record<string, string> = { slack: 'message_send', kakaotalk: 'message_send', teams: 'message_send', figma: 'comment' }
/** 쓰기 스위치의 이름 */
export const writeLabel = (cap: Cap, provider: string) => tKey(`settings.connections.cap.${ONLY_WRITE[provider] ?? cap}`)
/** 비밀을 여기 넣지 않고 브라우저에서 로그인하는 길 */
export const inBrowser = (setup: ConnectionSetup) => setup.auth === 'browser' || setup.auth === 'gh' || setup.auth === 'own_app'

export interface Way {
  provider: string
  setup: ConnectionSetup
}

export const waysOf = (providers: ConnectionProvider[]): Way[] => providers.flatMap((p) => p.setups.map((setup) => ({ provider: p.id, setup })))

const byAddress = (ways: Way[], address: string) => ways.find((w) => w.setup.domains.includes(address.split('@')[1]?.trim().toLowerCase() ?? ''))

export function ConnectDialog({
  ways,
  connection,
  onRecheck,
  onClose,
  onOutcome,
}: {
  /** 여럿이면(메일) 하나를 고른다 */
  ways: Way[]
  /** 있으면 그 연결의 로그인만 새로 받는다 */
  connection?: AccountConnection
  onRecheck: () => void
  onClose: () => void
  onOutcome: (o: ConnectOutcome) => void
}) {
  const t = useT()
  const [picked, setPicked] = React.useState((ways.length > 1 && ways.find((w) => w.provider === OTHER_MAIL)?.provider) || ways[0]!.provider)
  const way = ways.find((w) => w.provider === picked) ?? ways[0]!
  const { provider, setup } = way
  const service = tKey(setup.name_key)
  const many = ways.length > 1
  const mail = setup.kind === 'mail'
  const address = mail || !!setup.address_domain
  const browser = inBrowser(setup)
  const own = setup.auth === 'own_app'
  const serverOf = (kind: string) => connection?.accounts.find((a) => a.transport?.kind === kind)?.server
  const [username, setUsername] = React.useState(connection?.username ?? '')
  const [secret, setSecret] = React.useState('')
  const [clientId, setClientId] = React.useState(connection?.client_id ?? '')
  const [server, setServer] = React.useState(serverOf(mail ? 'imap' : 'cal_dav') ?? setup.server ?? '')
  const [sendServer, setSendServer] = React.useState(serverOf('smtp') ?? setup.send_server ?? '')
  const [name, setName] = React.useState(connection?.name ?? '')
  const [note, setNote] = React.useState(connection?.note ?? '')
  const [task, setTask] = React.useState(true)
  const [write, setWrite] = React.useState(true)
  const [busy, setBusy] = React.useState(false)
  const secretWords = SECRETS[setup.auth === 'secret_url' || setup.auth === 'personal_token' ? setup.auth : 'app_password']
  const rule = setup.task_source ? TASK_RULES[setup.task_source] : undefined
  const writes = setup.caps.find((c) => WRITE_CAPS.includes(c))
  const asksServer = mail || setup.asks_server
  const ready = !setup.missing && (!own || isClientId(clientId)) && (browser || !!secret.trim()) && (setup.auth !== 'app_password' || !!username.trim()) && (!asksServer || !!server.trim())

  const pick = (id: string) => {
    const next = ways.find((w) => w.provider === id)
    if (!next || id === picked) return
    setPicked(id)
    setServer(next.setup.server ?? '')
    setSendServer(next.setup.send_server ?? '')
  }
  const typeAddress = (v: string) => {
    setUsername(v)
    const known = many && byAddress(ways, v)
    if (known) pick(known.provider)
  }
  const leaveAddress = () => {
    if (many && setup.domains.length > 0 && username.includes('@') && !byAddress(ways, username)) pick(OTHER_MAIL)
  }

  const submit = async () => {
    setBusy(true)
    const args: ConnectArgs = { provider, setup: setup.id }
    if (!browser) args.secret = secret
    if (own) args.client_id = clientId.trim()
    if (setup.auth === 'app_password') args.username = username.trim()
    if (asksServer) args.server = server.trim()
    if (mail && sendServer.trim()) args.send_server = sendServer.trim()
    if (connection) args.connection = connection.key
    else Object.assign(args, { task, write })
    if (name.trim()) args.name = name.trim()
    if (note.trim()) args.note = note.trim()
    const o = await act('accounts.connect', args)
    setBusy(false)
    if (!o) return
    if (o.kind === 'saved') toast(t(o.renewed ? 'settings.connections.login_renewed' : 'settings.connections.login_saved', { provider: service, identity: o.identity }), { level: 'ok' })
    onClose()
    onOutcome(o)
  }

  const primary = setup.missing ? (
    <Button variant="primary" onClick={onRecheck}>
      {t('settings.connections.recheck')}
    </Button>
  ) : (
    <Button variant="primary" disabled={busy || !ready} onClick={() => void submit()}>
      {browser ? busy ? <LoginStarting /> : t('settings.connections.sign_in_browser') : t('settings.connections.login_save')}
    </Button>
  )

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.connect_title', { provider: many ? t('settings.connections.mail') : service })}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            {primary}
          </>
        }
      >
        <div className="flex flex-col gap-4">
          {setup.blocked.map((b) => (
            <p key={b.cap} className="text-sub text-ink2">
              {tKey(b.reason_key)}
            </p>
          ))}
          {setup.missing ? <Steps steps={[GH_INSTALL]} service={service} /> : null}
          {setup.auth === 'app_password' ? (
            <Field label={t(address ? 'settings.connections.address' : 'settings.connections.username')} htmlFor="connect-username">
              <Input
                id="connect-username"
                autoComplete="off"
                value={username}
                onChange={(e) => typeAddress(e.target.value)}
                onBlur={leaveAddress}
                placeholder={setup.address_domain ? `name@${setup.address_domain}` : address ? t('settings.connections.address_example') : undefined}
              />
            </Field>
          ) : null}
          {many ? (
            <Field label={t('settings.connections.mail_service')} hint={setup.caps.map((c) => tKey(`settings.connections.cap.${c}`)).join(' · ')} htmlFor="connect-service">
              <Select id="connect-service" value={provider} onValueChange={pick} options={ways.map((w) => ({ value: w.provider, label: tKey(w.setup.name_key) }))} />
            </Field>
          ) : null}
          <Steps steps={setup.steps} service={service} />
          {own ? <SlackApp url={setup.new_app_url} value={clientId} onChange={setClientId} /> : null}
          {setup.auth === 'personal_token' ? <FigmaToken /> : null}
          {browser ? null : (
            <Field label={t(secretWords.label)} hint={t(connection ? 'settings.connections.secret_set' : secretWords.hint)} htmlFor="connect-secret">
              <Input id="connect-secret" type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
            </Field>
          )}
          {asksServer ? (
            <Field label={t(mail ? 'settings.connections.receive_server' : 'settings.connections.server')} htmlFor="connect-server">
              <Input id="connect-server" autoComplete="off" value={server} onChange={(e) => setServer(e.target.value)} placeholder={mail ? IMAP_EXAMPLE : SERVER_EXAMPLE} />
            </Field>
          ) : null}
          {mail ? (
            <Field label={t('settings.connections.send_server')} htmlFor="connect-send-server" hint={setup.asks_send_server ? t('settings.connections.send_server_hint') : undefined}>
              <Input id="connect-send-server" autoComplete="off" value={sendServer} onChange={(e) => setSendServer(e.target.value)} placeholder={SEND_EXAMPLE} />
            </Field>
          ) : null}
          {connection ? null : (
            <>
              <NameFields name={name} note={note} onName={setName} onNote={setNote} />
              {setup.task_source || writes ? (
                <div className="flex flex-col gap-2">
                  {setup.task_source ? <StartCheck id="connect-task" label={t('settings.connections.start_task')} hint={rule && t(rule)} checked={task} onChange={setTask} /> : null}
                  {writes ? <StartCheck id="connect-write" label={writeLabel(writes, provider)} checked={write} onChange={setWrite} /> : null}
                </div>
              ) : null}
            </>
          )}
        </div>
      </DialogContent>
    </Dialog>
  )
}

const SECRETS = {
  app_password: { label: 'settings.connections.password', hint: 'settings.connections.login_hint' },
  secret_url: { label: 'settings.connections.setup_url', hint: 'settings.connections.url_hint' },
  personal_token: { label: 'settings.connections.token', hint: 'settings.connections.token_hint' },
} as const

const shotOf = (s: SetupStep): string | undefined => SHOTS[`./shots/${s.text_key.split('.').at(-1)}.${getLang()}.png`]

function Steps({ steps, service }: { steps: SetupStep[]; service: string }) {
  const t = useT()
  if (steps.length === 0) return null
  return (
    <ol className="flex flex-col gap-2">
      {steps.map((s, i) => (
        <li key={s.text_key} className="flex items-start gap-2.5">
          <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-selected text-meta font-medium text-ink">{i + 1}</span>
          <div className="min-w-0 flex-1">
            <p className="text-sub text-ink">{tKey(s.text_key, { service })}</p>
            {shotOf(s) ? <img src={shotOf(s)} width={SHOT_WIDTH} alt={tKey(s.text_key, { service })} className="mt-2 h-auto max-w-full rounded-md border border-line" /> : null}
          </div>
          {s.url ? (
            <Button size="sm" onClick={() => void openUrl(s.url!)}>
              <ExternalLink />
              {t('settings.connections.open_page')}
            </Button>
          ) : null}
        </li>
      ))}
    </ol>
  )
}

export function StartCheck({ id, label, hint, checked, disabled, onChange }: { id: string; label: string; hint?: string; checked: boolean; disabled?: boolean; onChange?: (on: boolean) => void }) {
  return (
    <div className="flex items-start gap-2">
      <Checkbox id={id} className="mt-0.5" checked={checked} disabled={disabled} aria-describedby={hint ? `${id}-hint` : undefined} onCheckedChange={(on) => onChange?.(on === true)} />
      <div className="min-w-0">
        <label htmlFor={id} className={cn('block text-sub', disabled ? 'text-ink2' : 'text-ink')}>
          {label}
        </label>
        {hint ? (
          <p id={`${id}-hint`} className="text-meta text-ink2">
            {hint}
          </p>
        ) : null}
      </div>
    </div>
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
