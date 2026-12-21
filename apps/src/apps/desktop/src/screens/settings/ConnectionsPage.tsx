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
} from '@tting-task-manager/ui'
import { Cable, MoreHorizontal, Plus } from 'lucide-react'
import { fixtureMode, openUrl } from '../../api'
import type { AccountConnection, ConnectedAccount, ConnectOutcome, PendingLogin } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { CopyButton } from '../../parts/code-line'
import { loginOf, LoginStarting, LoginWaiting, useStarting, useWaiting } from '../../parts/login-wait'
import { act, useLatest } from '../../shell/data'
import { CliMcpSection } from './CliMcp'
import { ConnectDialog, inBrowser, NameFields, StartCheck, type Way, waysOf, WRITE_CAPS, writeLabel } from './ConnectDialog'
import { isLocalApp, LocalFix, localHint, LocalLines, LocalService } from './LocalApps'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'
import { AccountLabel, TaskMcpSection } from './TaskMcp'

const MCP_URL_EXAMPLE = 'https://mcp.example.com/mcp'
/** 사용자 지정 MCP 서버의 제공자 이름 */
const CUSTOM = 'custom'
/** 따로 한 줄로 보이는 메일 서비스 수. 나머지는 「다른 메일」에서 고른다 */
const MAIL_ROWS = 5

type Device = Extract<ConnectOutcome, { kind: 'device' }>
/** 연결 창이 열린 길. connection 이 있으면 그 연결을 다시 잇는다 */
interface Target {
  kind?: 'mail'
  provider?: string
  setup?: string
  connection?: AccountConnection
}

export function ConnectionsPage() {
  const t = useT()
  const catalog = useLatest('accounts.catalog', {}, { scopes: ['accounts'] })
  const list = useLatest('accounts.list', {}, { scopes: ['accounts'] })
  const tasks = useLatest('task_mcp.list', {}, { scopes: ['accounts', 'tasks'] })
  const [target, setTarget] = React.useState<Target | null>(null)
  const [custom, setCustom] = React.useState(false)
  const [device, setDevice] = React.useState<Device | null>(null)
  const [del, setDel] = React.useState<AccountConnection | null>(null)
  const [rename, setRename] = React.useState<AccountConnection | null>(null)
  const providers = catalog.data?.items ?? []
  const ways = waysOf(providers)
  const mails = ways.filter((w) => w.setup.kind === 'mail')
  const tools = ways.filter((w) => w.setup.kind === 'tool')
  const calendars = ways.filter((w) => w.setup.kind === 'calendar')
  const messengers = ways.filter((w) => w.setup.kind === 'messenger')
  const closed = providers.filter((p) => p.setups.length === 0)
  const wayOf = (c: AccountConnection) => ways.find((w) => w.provider === c.provider && w.setup.id === c.setup)
  const service = (c: AccountConnection) => {
    const key = wayOf(c)?.setup.name_key ?? providers.find((p) => p.id === c.provider)?.name_key
    return key ? tKey(key) : t('server.provider.custom')
  }
  // 같은 서비스의 계정끼리 붙여 놓는다
  const order = (c: AccountConnection) => providers.findIndex((p) => p.id === c.provider) >>> 0
  const items = [...(list.data?.items ?? [])].sort((a, b) => order(a) - order(b))
  // 브라우저에서 마치기를 기다리는 로그인. 그 줄의 단추 자리에 보인다
  const logins = useWaiting(list.data?.logins)
  const error = catalog.error ?? list.error ?? tasks.error
  const reload = () => {
    catalog.reload()
    list.reload()
    tasks.reload()
  }

  // 로그인이 끝나면 목록이 바뀐다. 그때 코드 창을 닫는다
  React.useEffect(() => setDevice(null), [list.data])

  /** 연결을 시작한 결과를 잇는다. 브라우저에서 마치기를 기다리게 됐으면 true */
  const handle = async (o: ConnectOutcome | undefined): Promise<boolean> => {
    if (!o) return false
    if (o.kind === 'device') {
      setDevice(o)
      if (!fixtureMode) await openUrl(o.verification_uri)
      return false
    }
    if (o.kind === 'browser') {
      if (!fixtureMode) await openUrl(o.url)
      toast(t('settings.connections.continue_in_browser'), { level: 'info' })
    }
    reload()
    return o.kind === 'browser'
  }

  /** 이 연결을 다시 잇는 법. 앞선 버전에서 키로 만든 연결도 브라우저로 잇는다. 길이 닫힌 서비스면 없다 */
  const again = (c: AccountConnection): (() => Promise<boolean> | void) | undefined => {
    if (isLocalApp(c)) return undefined
    const url = c.accounts[0]?.mcp_url
    if (c.provider === CUSTOM) return url ? async () => handle(await act('accounts.add_custom_mcp', { url, connection: c.key })) : undefined
    const login = ways.find((w) => w.provider === c.provider && w.setup.id === (c.setup === 'api_key' ? 'oauth' : c.setup))
    if (!login) return undefined
    if (!inBrowser(login.setup) || login.setup.missing) return () => setTarget({ provider: login.provider, setup: login.setup.id, connection: c })
    return async () => handle(await act('accounts.connect', { provider: login.provider, setup: login.setup.id, connection: c.key }))
  }

  const setWrite = async (a: ConnectedAccount, enabled: boolean) => {
    const r = await act('accounts.set_write', { account: a.name, enabled })
    if (r && 'kind' in r) await handle(r)
    else list.reload()
  }

  const usedBy = (w: Way) => items.filter((c) => c.provider === w.provider && (w.setup.kind === 'tool' || c.setup === w.setup.id))
  const shown = mails.filter((w, i) => i < MAIL_ROWS || usedBy(w).length > 0)
  const rest = mails.filter((w) => !shown.includes(w))
  const opened = target && (target.kind ? [...rest, ...shown] : ways.filter((w) => w.provider === target.provider && w.setup.id === target.setup))
  const row = (w: Way) => {
    const used = usedBy(w)
    const waiting = inBrowser(w.setup) ? loginOf(logins, { provider: w.provider }) : undefined
    const can = w.setup.kind === 'mail' ? w.setup.caps.map((c) => tKey(`settings.connections.cap.${c}`)).join(' · ') : tKey(`settings.connections.desc.${w.provider}`)
    return (
      <SettingsRow
        key={`${w.provider}.${w.setup.id}`}
        data-service={w.setup.kind === 'tool' ? w.provider : `${w.provider}.${w.setup.kind}`}
        label={
          <span className="flex items-center gap-2">
            {tKey(w.setup.name_key)}
            {used.length > 0 ? <Badge tone="outline">{used.length}</Badge> : null}
          </span>
        }
        hint={used.length > 0 ? used.map((c) => c.identity ?? c.name).join(', ') : can}
      >
        {waiting ? (
          <LoginWaiting login={waiting} />
        ) : (
          <Button size="sm" variant="secondary" onClick={() => setTarget({ provider: w.provider, setup: w.setup.id })}>
            <Plus />
            {t('settings.connections.add_account')}
          </Button>
        )}
      </SettingsRow>
    )
  }
  const customWaiting = loginOf(logins, { provider: CUSTOM })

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
            service={service(c)}
            password={wayOf(c)?.setup.auth === 'app_password' || wayOf(c)?.setup.auth === 'secret_url'}
            login={loginOf(logins, { connection: c.key })}
            onReconnect={again(c)}
            onRename={() => setRename(c)}
            isTask={c.accounts.some((a) => tasks.data?.items.some((r) => r.account === a.name && r.enabled))}
            onWrite={(a, on) => void setWrite(a, on)}
            onChanged={list.reload}
            onRemove={() => setDel(c)}
          />
        ))}
      </SettingsSection>

      <TaskMcpSection connections={list.data && items} rows={tasks.data?.items ?? []} service={service} onChanged={tasks.reload} />

      <SettingsSection title={t('settings.connections.services')} description={t('settings.connections.services_hint')}>
        {tools.map(row)}
        <SettingsRow data-service={CUSTOM} label={t('settings.connections.custom')} hint={t('settings.connections.custom_hint')}>
          {customWaiting ? (
            <LoginWaiting login={customWaiting} />
          ) : (
            <Button size="sm" variant="secondary" onClick={() => setCustom(true)}>
              <Plus />
              {t('settings.connections.add_custom')}
            </Button>
          )}
        </SettingsRow>
        {closed.map((p) => (
          <SettingsRow key={p.id} data-service={p.id} label={<span className="text-ink2">{tKey(p.name_key)}</span>}>
            <span className="text-meta text-ink2">{t('settings.connections.no_browser_login')}</span>
          </SettingsRow>
        ))}
      </SettingsSection>

      {mails.length > 0 ? (
        <SettingsSection title={t('settings.connections.mail')}>
          {shown.map(row)}
          {rest.length > 0 ? (
            <SettingsRow
              data-service="mail"
              label={t('settings.connections.other_mail')}
              hint={t('settings.connections.mail_hint', {
                services: rest
                  .filter((w) => w.setup.domains.length > 0)
                  .slice(0, MAIL_ROWS)
                  .map((w) => tKey(w.setup.name_key))
                  .join(' · '),
              })}
            >
              <Button size="sm" variant="secondary" onClick={() => setTarget({ kind: 'mail' })}>
                <Plus />
                {t('settings.connections.add_account')}
              </Button>
            </SettingsRow>
          ) : null}
        </SettingsSection>
      ) : null}
      {calendars.length > 0 ? <SettingsSection title={t('settings.connections.calendar')}>{calendars.map(row)}</SettingsSection> : null}
      {messengers.length > 0 ? (
        <SettingsSection title={t('settings.connections.messenger')}>
          {messengers.map((w) =>
            w.setup.auth === 'local_app' ? <LocalService key={w.provider} way={w} connection={usedBy(w)[0]} onConnected={list.reload} /> : row(w),
          )}
        </SettingsSection>
      ) : null}

      <CliMcpSection />

      {opened?.length ? (
        <ConnectDialog ways={opened} connection={target?.connection} onRecheck={catalog.reload} onClose={() => setTarget(null)} onOutcome={(o) => void handle(o)} />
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
        description={del && isLocalApp(del) ? t('settings.connections.remove_body_local', { name: service(del) }) : t('settings.connections.remove_body')}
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
  service,
  password,
  isTask,
  login,
  onReconnect,
  onRename,
  onWrite,
  onChanged,
  onRemove,
}: {
  connection: AccountConnection
  service: string
  /** 다시 이을 때 비밀번호 · 주소를 새로 넣는다 */
  password: boolean
  isTask: boolean
  /** 이 연결을 다시 잇는 로그인이 브라우저에서 기다리는 중 */
  login: PendingLogin | undefined
  /** 브라우저로 다시 이으면 그 결과(기다리게 됐는가)를, 창을 여는 길이면 아무것도 돌려주지 않는다 */
  onReconnect: (() => Promise<boolean> | void) | undefined
  onRename: () => void
  onWrite: (a: ConnectedAccount, on: boolean) => void
  onChanged: () => void
  onRemove: () => void
}) {
  const t = useT()
  const stale = c.status !== 'connected'
  const local = isLocalApp(c)
  const fix = localHint(c)
  const again = password ? t('settings.connections.change_login') : t('settings.connections.reconnect')
  // 브라우저 로그인은 주소를 받아 오는 동안 한 번만 눌린다. 창을 여는 길(비밀번호 · 주소)은 기다릴 것이 없다
  const [starting, start] = useStarting(login)
  const reconnect = () => {
    if (starting) return
    const opening = onReconnect?.()
    if (opening instanceof Promise) start(() => opening)
  }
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
      hint={fix ? t(fix) : (c.note ?? (stale && !local && !onReconnect ? t('settings.connections.no_browser_login') : null))}
      below={
        <div className="flex flex-col gap-1.5 pl-5">
          {c.accounts.map((a) =>
            local ? (
              <LocalLines key={a.name} connection={c} account={a} onWrite={(on) => onWrite(a, on)} onChanged={onChanged} />
            ) : (
              <AccountLine key={a.name} account={a} messenger={c.setup === 'own_app'} disabled={stale} onWrite={(on) => onWrite(a, on)} />
            ),
          )}
          {c.client_id ? (
            <p className="flex min-h-6 items-center gap-2 text-meta text-ink2">
              {t('settings.connections.client_id')}
              <span className="truncate font-mono">{c.client_id}</span>
              <CopyButton text={c.client_id} />
            </p>
          ) : null}
        </div>
      }
    >
      {local ? (
        <LocalFix provider={c.provider} status={c.status} />
      ) : login ? (
        <LoginWaiting login={login} />
      ) : (stale || starting) && onReconnect ? (
        <Button size="sm" variant="accent" disabled={starting} onClick={reconnect}>
          {starting ? <LoginStarting /> : again}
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
          {onReconnect && !login ? <MenuItem onSelect={reconnect}>{again}</MenuItem> : null}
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
function AccountLine({ account: a, messenger, disabled, onWrite }: { account: ConnectedAccount; messenger: boolean; disabled: boolean; onWrite: (on: boolean) => void }) {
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
          {writeLabel(write, messenger)}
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
  const [write, setWrite] = React.useState(true)
  const [busy, setBusy] = React.useState(false)
  const add = async () => {
    setBusy(true)
    const r = await act('accounts.add_custom_mcp', { url: url.trim(), name: name.trim(), note: note.trim(), write })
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
              {busy ? <LoginStarting /> : t('settings.connections.connect')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-4">
          <Field label={t('settings.connections.mcp_url')} htmlFor="custom-mcp-url">
            <Input id="custom-mcp-url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder={MCP_URL_EXAMPLE} />
          </Field>
          <NameFields name={name} note={note} onName={setName} onNote={setNote} />
          <div className="flex flex-col gap-2">
            <StartCheck id="custom-mcp-task" label={t('settings.connections.start_task')} hint={t('settings.task_mcp.unsupported')} checked={false} disabled />
            <StartCheck id="custom-mcp-write" label={t('settings.connections.cap.write')} checked={write} onChange={setWrite} />
          </div>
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
              {t('settings.connections.open_page')}
            </Button>
          </>
        }
      >
        <div className="flex items-center justify-center gap-2">
          <p className="font-mono text-title font-semibold tracking-widest text-ink">{device.user_code}</p>
          <CopyButton text={device.user_code} />
        </div>
      </DialogContent>
    </Dialog>
  )
}
