// 설정 → 연결: 연결한 것(이름 · 계정 · 쓰기)과 붙을 수 있는 서비스. 토큰 · 비밀번호는 화면에 오지 않는다.
import * as React from 'react'
import {
  AlertDialog,
  Badge,
  Button,
  Dialog,
  DialogContent,
  Dot,
  EmptyState,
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
  cn,
  toast,
} from '@tting-os/ui'
import { Cable, MoreHorizontal, Plus } from 'lucide-react'
import { fixtureMode, openUrl } from '../../api'
import type { AccountConnection, Cap, ConnectedAccount, ConnectionProvider, ConnectOutcome } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { ConnectDialog, type ConnectTarget, NameFields } from './ConnectDialog'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'
import { AccountLabel, TaskMcpSection } from './TaskMcp'
import { useSetter } from './useSettings'

const MCP_URL_EXAMPLE = 'https://mcp.example.com/mcp'
const WRITE_CAPS: readonly Cap[] = ['write', 'mail_send', 'cal_write']

type Device = Extract<ConnectOutcome, { kind: 'device' }>

export function ConnectionsPage() {
  const t = useT()
  const catalog = useLatest('accounts.catalog', {}, { scopes: ['accounts'] })
  const list = useLatest('accounts.list', {}, { scopes: ['accounts'] })
  const tasks = useLatest('task_mcp.list', {}, { scopes: ['accounts', 'tasks'] })
  const settings = useSetter()
  const [target, setTarget] = React.useState<ConnectTarget | null>(null)
  const [custom, setCustom] = React.useState(false)
  const [device, setDevice] = React.useState<Device | null>(null)
  const [del, setDel] = React.useState<AccountConnection | null>(null)
  const [rename, setRename] = React.useState<AccountConnection | null>(null)
  const providers = catalog.data?.items ?? []
  const providerOf = (c: AccountConnection) => providers.find((p) => p.id === c.provider)
  const service = (c: AccountConnection) => {
    const p = providerOf(c)
    return p ? tKey(p.name_key) : t('server.provider.custom')
  }
  // 같은 서비스의 계정끼리 붙여 놓는다
  const order = (c: AccountConnection) => providers.findIndex((p) => p.id === c.provider) >>> 0
  const items = [...(list.data?.items ?? [])].sort((a, b) => order(a) - order(b))
  const error = catalog.error ?? list.error ?? tasks.error
  const reload = () => {
    catalog.reload()
    list.reload()
    tasks.reload()
  }

  const handle = async (o: ConnectOutcome | undefined, p?: ConnectionProvider) => {
    if (!o) return
    if (o.kind === 'browser') {
      if (!fixtureMode) await openUrl(o.url)
      toast(t('settings.connections.continue_in_browser'), { level: 'info' })
    } else if (o.kind === 'device') {
      setDevice(o)
      if (!fixtureMode) await openUrl(o.verification_uri)
    } else if (o.kind === 'manual') {
      toast(t('settings.connections.needs_my_app', { provider: p ? tKey(p.name_key) : o.provider }), { level: 'warn' })
    }
    reload()
  }

  const reconnect = async (c: AccountConnection) => {
    const p = providers.find((x) => x.id === c.provider)
    const oauth = p?.setups.find((s) => s.id === c.setup)?.auth === 'oauth'
    if (p && (!oauth || c.method === 'my_app')) return setTarget({ provider: p, connection: c })
    if (p) return handle(await act('accounts.connect', { provider: p.id, setup: 'oauth', connection: c.key }), p)
    const url = c.accounts[0]?.mcp_url
    if (url) return handle(await act('accounts.add_custom_mcp', { url, connection: c.key }))
  }

  const setWrite = async (a: ConnectedAccount, enabled: boolean) => {
    const r = await act('accounts.set_write', { account: a.name, enabled })
    if (r && 'kind' in r) await handle(r)
    else list.reload()
  }

  const setShared = async (on: boolean) => {
    if (await settings.set('tting.shared_oauth', on)) catalog.reload()
  }

  return (
    <SettingsPage title={t('settings.menu.connections')} description={t('settings.menu_desc.connections')}>
      {error && !(catalog.data && list.data) ? (
        <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>
          {error}
        </ErrorLine>
      ) : null}
      <SettingsSection title={t('settings.connections.connected')} description={t('settings.connections.connected_hint')}>
        {list.data && items.length === 0 ? (
          <SettingsBlock>
            <EmptyState icon={<Cable />} title={t('settings.connections.none')} />
          </SettingsBlock>
        ) : null}
        {items.map((c) => (
          <ConnectionRow
            key={c.key}
            connection={c}
            provider={providerOf(c)}
            service={service(c)}
            onReconnect={() => void reconnect(c)}
            onRename={() => setRename(c)}
            isTask={c.accounts.some((a) => tasks.data?.items.some((r) => r.account === a.name && r.enabled))}
            onWrite={(a, on) => void setWrite(a, on)}
            onRemove={() => setDel(c)}
          />
        ))}
      </SettingsSection>

      <TaskMcpSection connections={list.data && items} rows={tasks.data?.items ?? []} service={service} onChanged={tasks.reload} />

      <SettingsSection title={t('settings.connections.services')}>
        {providers.map((p) => (
          <SettingsRow key={p.id} label={tKey(p.name_key)} hint={tKey(`settings.connections.desc.${p.id}`)}>
            <Button size="sm" variant="secondary" onClick={() => setTarget({ provider: p })}>
              {items.some((c) => c.provider === p.id) ? t('settings.connections.add_account') : t('settings.connections.connect')}
            </Button>
          </SettingsRow>
        ))}
        <SettingsRow label={t('settings.connections.custom')} hint={t('settings.connections.custom_hint')}>
          <Button size="sm" variant="secondary" onClick={() => setCustom(true)}>
            <Plus />
            {t('settings.connections.add_custom')}
          </Button>
        </SettingsRow>
      </SettingsSection>

      <SettingsSection title={t('settings.connections.options')}>
        <SettingsRow htmlFor="shared-oauth" label={t('settings.connections.shared_oauth')} hint={t('settings.connections.shared_oauth_hint')}>
          <Switch id="shared-oauth" checked={catalog.data?.shared_oauth ?? true} disabled={!settings.data} onCheckedChange={(v) => void setShared(v)} />
        </SettingsRow>
      </SettingsSection>

      {target ? (
        <ConnectDialog
          target={target}
          redirectUri={catalog.data?.redirect_uri ?? ''}
          onClose={() => setTarget(null)}
          onOutcome={(o) => void handle(o, target.provider)}
        />
      ) : null}
      {rename ? <RenameDialog connection={rename} onClose={() => setRename(null)} onSaved={list.reload} /> : null}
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
        title={t('settings.connections.remove_title', { name: del?.name ?? '' })}
        description={t('settings.connections.remove_body')}
        confirmLabel={t('settings.connections.remove')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() =>
          del &&
          void act('accounts.remove', { connection: del.key }).then((r) => {
            if (r) toast(t('settings.connections.removed', { name: del.name }), { level: 'ok' })
            reload()
          })
        }
      />
    </SettingsPage>
  )
}

function ConnectionRow({
  connection: c,
  provider: p,
  service,
  isTask,
  onReconnect,
  onRename,
  onWrite,
  onRemove,
}: {
  connection: AccountConnection
  provider: ConnectionProvider | undefined
  service: string
  isTask: boolean
  onReconnect: () => void
  onRename: () => void
  onWrite: (a: ConnectedAccount, on: boolean) => void
  onRemove: () => void
}) {
  const t = useT()
  const stale = c.status !== 'connected'
  const login = !!p && p.setups.find((s) => s.id === c.setup)?.auth !== 'oauth'
  const again = login ? t('settings.connections.change_login') : t('settings.connections.reconnect')
  return (
    <SettingsRow
      data-connection={c.key}
      leading={<Dot tone={stale ? 'warn' : 'ok'} />}
      label={
        <AccountLabel connection={c} service={service}>
          {isTask ? <Badge tone="accent">{t('settings.task_mcp.title')}</Badge> : null}
          {stale ? <Badge tone="warn">{tKey(`settings.connections.status_${c.status}`)}</Badge> : null}
        </AccountLabel>
      }
      hint={c.note}
      below={
        <div className="flex flex-col gap-1.5 pl-5">
          {c.accounts.map((a) => (
            <AccountLine key={a.name} account={a} disabled={stale} onWrite={(on) => onWrite(a, on)} />
          ))}
        </div>
      }
    >
      {stale ? (
        <Button size="sm" variant="accent" onClick={onReconnect}>
          {again}
        </Button>
      ) : null}
      <Menu>
        <MenuTrigger asChild>
          <IconButton label={t('common.menu')} noTooltip>
            <MoreHorizontal />
          </IconButton>
        </MenuTrigger>
        <MenuContent>
          <MenuItem onSelect={onRename}>{t('settings.connections.rename')}</MenuItem>
          <MenuItem onSelect={onReconnect}>{again}</MenuItem>
          <MenuSeparator />
          <MenuItem danger onSelect={onRemove}>
            {t('settings.connections.remove')}
          </MenuItem>
        </MenuContent>
      </Menu>
    </SettingsRow>
  )
}

/** 이 연결로 할 수 있는 일 한 줄. 쓰기는 계정마다 켠다 */
function AccountLine({ account: a, disabled, onWrite }: { account: ConnectedAccount; disabled: boolean; onWrite: (on: boolean) => void }) {
  const write = a.caps.find((c) => WRITE_CAPS.includes(c))
  const reads = a.caps.filter((c) => !WRITE_CAPS.includes(c))
  return (
    <div className="flex min-h-6 items-center justify-between gap-4 text-meta text-ink2">
      <span className="truncate">
        {reads.map((c) => tKey(`settings.connections.cap.${c}`)).join(' · ')}
        {a.server ? <span className={cn('font-mono text-ink2', reads.length > 0 && 'ml-2')}>{a.server}</span> : null}
      </span>
      {write ? (
        <label className="flex shrink-0 items-center gap-2" htmlFor={`write-${a.name}`}>
          {tKey(`settings.connections.cap.${write}`)}
          <Switch id={`write-${a.name}`} checked={a.write} disabled={disabled} onCheckedChange={onWrite} />
        </label>
      ) : null}
    </div>
  )
}

function RenameDialog({ connection: c, onClose, onSaved }: { connection: AccountConnection; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const [name, setName] = React.useState(c.name)
  const [note, setNote] = React.useState(c.note ?? '')
  const save = async () => {
    if (!(await act('accounts.rename', { connection: c.key, name: name.trim(), note }))) return
    onClose()
    onSaved()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.rename_title')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!name.trim()} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-4">
          <NameFields name={name} note={note} onName={setName} onNote={setNote} />
        </div>
      </DialogContent>
    </Dialog>
  )
}

function CustomDialog({ onClose, onAdded }: { onClose: () => void; onAdded: (o: ConnectOutcome) => void }) {
  const t = useT()
  const [url, setUrl] = React.useState('')
  const [name, setName] = React.useState('')
  const [note, setNote] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const add = async () => {
    setBusy(true)
    const r = await act('accounts.add_custom_mcp', { url: url.trim(), name: name.trim(), note: note.trim() })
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
        <div className="flex flex-col gap-4">
          <Field label={t('settings.connections.mcp_url')} htmlFor="custom-mcp-url">
            <Input id="custom-mcp-url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder={MCP_URL_EXAMPLE} />
          </Field>
          <NameFields name={name} note={note} onName={setName} onNote={setNote} />
        </div>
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
