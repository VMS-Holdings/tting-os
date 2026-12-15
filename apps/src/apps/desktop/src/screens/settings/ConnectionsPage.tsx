// 설정 → 연결: 서드파티 MCP 계정. 토큰은 화면에 오지 않고, 내 앱 시크릿은 쓰기만 한다.
import * as React from 'react'
import {
  AlertDialog,
  Badge,
  Button,
  Dialog,
  DialogContent,
  Dot,
  ErrorLine,
  Field,
  IconButton,
  Input,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  Switch,
  toast,
} from '@tting-os/ui'
import { MoreHorizontal, Plus } from 'lucide-react'
import { fixtureMode, openUrl } from '../../api'
import type { ConnectedAccount, ConnectionProvider, ConnectOutcome, LoginKind } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const MCP_URL_EXAMPLE = 'https://mcp.example.com/mcp'
const SERVER_EXAMPLE = 'https://caldav.example.com'

type Device = Extract<ConnectOutcome, { kind: 'device' }>
type LoginTarget = { provider: ConnectionProvider; kind: LoginKind; account?: ConnectedAccount }

const isLogin = (a: ConnectedAccount) => a.method === 'password' || a.method === 'api_key'

export function ConnectionsPage() {
  const t = useT()
  const list = useLatest('accounts.list', {}, { scopes: ['accounts'] })
  const settings = useSetter()
  const [myApp, setMyApp] = React.useState<ConnectionProvider | null>(null)
  const [custom, setCustom] = React.useState(false)
  const [device, setDevice] = React.useState<Device | null>(null)
  const [del, setDel] = React.useState<ConnectedAccount | null>(null)
  const [login, setLogin] = React.useState<LoginTarget | null>(null)
  const data = list.data

  const handle = async (o: ConnectOutcome | undefined, p?: ConnectionProvider) => {
    if (!o) return
    if (o.kind === 'browser') {
      if (!fixtureMode) await openUrl(o.url)
      toast(t('settings.connections.continue_in_browser'), { level: 'info' })
    } else if (o.kind === 'device') {
      setDevice(o)
      if (!fixtureMode) await openUrl(o.verification_uri)
    } else if (o.options[0] === 'my_app' && p) {
      setMyApp(p)
      toast(t('settings.connections.needs_my_app', { provider: tKey(p.name_key) }), { level: 'info' })
    } else if (p?.logins.some((l) => l.kind === 'api_key')) {
      setLogin({ provider: p, kind: 'api_key' })
    } else {
      toast(t('settings.connections.api_key_only', { provider: p ? tKey(p.name_key) : o.provider }), { level: 'warn' })
    }
    list.reload()
  }

  const connect = async (p: ConnectionProvider, account?: string) =>
    handle(await act('accounts.connect', account ? { provider: p.id, account } : { provider: p.id }), p)

  const reconnect = async (a: ConnectedAccount) => {
    const p = data?.providers.find((x) => x.id === a.provider)
    if (p && isLogin(a)) return setLogin({ provider: p, kind: a.method === 'password' ? 'password' : 'api_key', account: a })
    if (p) return connect(p, a.name)
    if (a.mcp_url) return handle(await act('accounts.add_custom_mcp', { url: a.mcp_url }))
  }

  const setWrite = async (a: ConnectedAccount, enabled: boolean) => {
    const r = await act('accounts.set_write', { account: a.name, enabled })
    if (r && 'kind' in r) await handle(r)
    else list.reload()
  }

  const setShared = async (on: boolean) => {
    if (await settings.set('tting.shared_oauth', on)) list.reload()
  }

  const rows = (a: ConnectedAccount) => (
    <AccountRow key={a.name} account={a} onReconnect={() => void reconnect(a)} onWrite={(v) => void setWrite(a, v)} onRemove={() => setDel(a)} />
  )

  return (
    <SettingsPage title={t('settings.menu.connections')} description={t('settings.menu_desc.connections')}>
      {list.error && !data ? (
        <ErrorLine onRetry={list.reload} retryLabel={t('common.retry')}>
          {list.error}
        </ErrorLine>
      ) : null}
      <SettingsSection title={t('settings.connections.services')}>
        {(data?.providers ?? []).map((p) => (
          <React.Fragment key={p.id}>
            <SettingsRow label={tKey(p.name_key)} hint={tKey(`settings.connections.desc.${p.id}`)}>
              <ConnectedState accounts={p.accounts} />
              {p.oauth || p.logins[0] ? (
                <Button size="sm" variant="secondary" onClick={() => (p.oauth ? void connect(p) : setLogin({ provider: p, kind: p.logins[0]!.kind }))}>
                  {p.accounts.length ? t('settings.connections.add_account') : t('settings.connections.connect')}
                </Button>
              ) : null}
              <Menu>
                <MenuTrigger asChild>
                  <IconButton label={t('common.menu')} noTooltip>
                    <MoreHorizontal />
                  </IconButton>
                </MenuTrigger>
                <MenuContent>
                  {p.oauth ? <MenuItem onSelect={() => setMyApp(p)}>{t('settings.connections.my_app')}</MenuItem> : null}
                  {p.logins.map((l) => (
                    <MenuItem key={l.kind} onSelect={() => setLogin({ provider: p, kind: l.kind })}>
                      {l.kind === 'password' ? t('settings.connections.login_password') : t('settings.connections.api_key')}
                    </MenuItem>
                  ))}
                </MenuContent>
              </Menu>
            </SettingsRow>
            {p.accounts.map(rows)}
          </React.Fragment>
        ))}
      </SettingsSection>

      <SettingsSection title={t('settings.connections.custom')}>
        <SettingsRow label={t('settings.connections.add_custom')} hint={t('settings.connections.custom_hint')}>
          <Button size="sm" variant="secondary" onClick={() => setCustom(true)}>
            <Plus />
            {t('settings.connections.add_custom')}
          </Button>
        </SettingsRow>
        {(data?.custom.accounts ?? []).map(rows)}
      </SettingsSection>

      <SettingsSection title={t('settings.connections.options')}>
        <SettingsRow htmlFor="shared-oauth" label={t('settings.connections.shared_oauth')} hint={t('settings.connections.shared_oauth_hint')}>
          <Switch id="shared-oauth" checked={data?.shared_oauth ?? true} disabled={!settings.data} onCheckedChange={(v) => void setShared(v)} />
        </SettingsRow>
        <SettingsRow label={t('settings.connections.redirect_uri')} hint={t('settings.connections.redirect_uri_hint')}>
          <span className="font-mono text-meta text-ink2">{data?.redirect_uri}</span>
        </SettingsRow>
      </SettingsSection>

      {login ? <LoginDialog target={login} onClose={() => setLogin(null)} onSaved={list.reload} /> : null}
      {myApp ? <MyAppDialog provider={myApp} redirectUri={data?.redirect_uri ?? ''} onClose={() => setMyApp(null)} onSaved={() => void connect(myApp)} /> : null}
      {custom ? (
        <CustomDialog
          onClose={() => setCustom(false)}
          onAdded={(o) => {
            setCustom(false)
            void handle(o)
          }}
        />
      ) : null}
      {device ? <DeviceDialog device={device} onClose={() => setDevice(null)} /> : null}
      <AlertDialog
        open={!!del}
        onOpenChange={(o) => !o && setDel(null)}
        title={t('settings.connections.remove_title', { name: del?.identity ?? del?.name ?? '' })}
        description={t('settings.connections.remove_body')}
        confirmLabel={t('settings.connections.remove')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() =>
          del &&
          void act('accounts.remove', { account: del.name }).then((r) => {
            if (r) toast(t('settings.connections.removed', { name: del.identity ?? del.name }), { level: 'ok' })
            list.reload()
          })
        }
      />
    </SettingsPage>
  )
}

function ConnectedState({ accounts }: { accounts: ConnectedAccount[] }) {
  const t = useT()
  if (accounts.length === 0) {
    return (
      <span className="flex items-center gap-1.5 text-meta text-ink2">
        <Dot tone="idle" />
        {t('settings.connections.not_connected')}
      </span>
    )
  }
  const bad = accounts.some((a) => a.status !== 'connected')
  return (
    <span className="flex items-center gap-1.5 text-meta text-ink2">
      <Dot tone={bad ? 'warn' : 'ok'} />
      {t('settings.connections.connected_count', { count: accounts.length })}
    </span>
  )
}

function AccountRow({
  account: a,
  onReconnect,
  onWrite,
  onRemove,
}: {
  account: ConnectedAccount
  onReconnect: () => void
  onWrite: (on: boolean) => void
  onRemove: () => void
}) {
  const t = useT()
  const stale = a.status !== 'connected'
  return (
    <div className="flex items-center justify-between gap-4 py-2.5 pr-4 pl-8">
      <div className="flex min-w-0 items-center gap-2">
        <Dot tone={stale ? 'warn' : 'ok'} />
        <span className="truncate text-body text-ink">{a.identity ?? a.name}</span>
        <span className="truncate font-mono text-meta text-ink2">{a.name}</span>
        {a.method === 'password' ? <Badge tone="outline">{t('settings.connections.login_password')}</Badge> : null}
        {a.method === 'api_key' ? <Badge tone="outline">{t('settings.connections.api_key')}</Badge> : null}
        {stale ? <Badge tone="warn">{tKey(`settings.connections.status_${a.status}`)}</Badge> : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {stale ? (
          <Button size="sm" variant="accent" onClick={onReconnect}>
            {isLogin(a) ? t('settings.connections.change_login') : t('settings.connections.reconnect')}
          </Button>
        ) : null}
        <label className="flex items-center gap-2 text-meta text-ink2" htmlFor={`write-${a.name}`}>
          {t('settings.connections.write')}
          <Switch id={`write-${a.name}`} checked={a.write} disabled={stale} onCheckedChange={onWrite} />
        </label>
        <Menu>
          <MenuTrigger asChild>
            <IconButton label={t('common.menu')} noTooltip>
              <MoreHorizontal />
            </IconButton>
          </MenuTrigger>
          <MenuContent>
            <MenuItem onSelect={onReconnect}>{isLogin(a) ? t('settings.connections.change_login') : t('settings.connections.reconnect')}</MenuItem>
            <MenuSeparator />
            <MenuItem danger onSelect={onRemove}>
              {t('settings.connections.remove')}
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
    </div>
  )
}

function MyAppDialog({ provider: p, redirectUri, onClose, onSaved }: { provider: ConnectionProvider; redirectUri: string; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const [clientId, setClientId] = React.useState(p.my_app?.client_id ?? '')
  const [secret, setSecret] = React.useState('')
  const save = async () => {
    const r = await act('accounts.set_my_app', secret.trim() ? { provider: p.id, client_id: clientId.trim(), secret } : { provider: p.id, client_id: clientId.trim() })
    if (!r) return
    toast(t('settings.connections.my_app_saved', { provider: tKey(p.name_key) }), { level: 'ok' })
    onClose()
    onSaved()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.my_app_title', { provider: tKey(p.name_key) })}
        description={t('settings.connections.my_app_hint', { redirect: redirectUri })}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!clientId.trim()} onClick={() => void save()}>
              {t('settings.connections.save_and_connect')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {p.my_app_note_key ? <p className="text-sub text-ink2">{tKey(p.my_app_note_key)}</p> : null}
          {p.my_app_url ? (
            <div>
              <Button onClick={() => void openUrl(p.my_app_url!)}>{t('settings.connections.my_app_open')}</Button>
            </div>
          ) : null}
          <Field label={t('settings.connections.client_id')} htmlFor="my-app-id">
            <Input id="my-app-id" autoComplete="off" value={clientId} onChange={(e) => setClientId(e.target.value)} />
          </Field>
          <Field
            label={t('settings.connections.client_secret')}
            htmlFor="my-app-secret"
            hint={p.my_app?.secret_set ? t('settings.connections.secret_set') : t('settings.connections.client_secret_hint')}
          >
            <Input id="my-app-secret" type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function LoginDialog({ target, onClose, onSaved }: { target: LoginTarget; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const { provider: p, kind, account } = target
  const spec = p.logins.find((l) => l.kind === kind)
  const [username, setUsername] = React.useState(account?.username ?? '')
  const [secret, setSecret] = React.useState('')
  const [server, setServer] = React.useState(account?.server ?? '')
  const [busy, setBusy] = React.useState(false)
  const password = kind === 'password'
  const needsServer = !!spec?.custom_server && spec.endpoints.some((e) => !e.server) && !account?.server
  const ready = !!secret.trim() && (!password || !!username.trim()) && (!needsServer || !!server.trim())
  const name = tKey(p.name_key)
  const save = async () => {
    setBusy(true)
    const r = await act('accounts.set_login', {
      provider: p.id,
      kind,
      secret,
      ...(password ? { username: username.trim() } : {}),
      ...(spec?.custom_server && server.trim() ? { server: server.trim() } : {}),
      ...(account ? { account: account.name } : {}),
    })
    setBusy(false)
    if (!r) return
    toast(t('settings.connections.login_saved', { provider: name, identity: r.identity }), { level: 'ok' })
    onClose()
    onSaved()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={password ? t('settings.connections.login_title_password', { provider: name }) : t('settings.connections.login_title_api_key', { provider: name })}
        description={t('settings.connections.login_hint')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={busy || !ready} onClick={() => void save()}>
              {t('settings.connections.login_save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {spec?.note_key ? <p className="text-sub text-ink2">{tKey(spec.note_key)}</p> : null}
          {password ? (
            <Field label={t('settings.connections.username')} htmlFor="login-username">
              <Input id="login-username" autoComplete="off" value={username} onChange={(e) => setUsername(e.target.value)} />
            </Field>
          ) : null}
          <Field
            label={password ? t('settings.connections.password') : t('settings.connections.api_key')}
            htmlFor="login-secret"
            hint={account ? t('settings.connections.secret_set') : undefined}
          >
            <Input id="login-secret" type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
          </Field>
          {spec?.custom_server ? (
            <Field
              label={t('settings.connections.server')}
              htmlFor="login-server"
              hint={needsServer ? t('settings.connections.server_required_hint') : t('settings.connections.server_hint')}
            >
              <Input
                id="login-server"
                autoComplete="off"
                value={server}
                onChange={(e) => setServer(e.target.value)}
                placeholder={needsServer ? SERVER_EXAMPLE : spec.endpoints.map((e) => e.server).filter(Boolean).join(' · ')}
              />
            </Field>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  )
}

function CustomDialog({ onClose, onAdded }: { onClose: () => void; onAdded: (o: ConnectOutcome) => void }) {
  const t = useT()
  const [url, setUrl] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const add = async () => {
    setBusy(true)
    const r = await act('accounts.add_custom_mcp', { url: url.trim() })
    setBusy(false)
    if (r) onAdded(r)
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.add_custom')}
        description={t('settings.connections.custom_hint')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={busy || !/^https?:\/\/\S+$/.test(url.trim())} onClick={() => void add()}>
              {t('settings.connections.connect')}
            </Button>
          </>
        }
      >
        <Field label={t('settings.connections.mcp_url')} htmlFor="custom-mcp-url">
          <Input id="custom-mcp-url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder={MCP_URL_EXAMPLE} />
        </Field>
      </DialogContent>
    </Dialog>
  )
}

function DeviceDialog({ device, onClose }: { device: Device; onClose: () => void }) {
  const t = useT()
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.device_title')}
        description={t('settings.connections.device_body')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.close')}</Button>
            <Button variant="primary" onClick={() => void openUrl(device.verification_uri)}>
              {t('settings.connections.device_open')}
            </Button>
          </>
        }
      >
        <p className="text-center font-mono text-title font-semibold tracking-widest text-ink">{device.user_code}</p>
      </DialogContent>
    </Dialog>
  )
}
