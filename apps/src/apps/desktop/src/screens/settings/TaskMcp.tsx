// 설정 → 연결의 Task MCP: 할 일로 쓸 계정 고르기 · 받은 것 · 볼 곳(링크) · 할 일 기준 · workspace 를 고르는 창 · 지원하는 서비스 안내.
import { Badge, Button, Dialog, DialogContent, EmptyState, ErrorLine, Field, IconButton, ListRow, Section, Select, SkeletonList, Spinner, Switch, Textarea } from '@tting-task-manager/ui'
import { ExternalLink, RefreshCw, Settings2 } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { AccountConnection, TaskMcp } from '../../api-types'
import { ago, type MsgKey, tKey, useT } from '../../i18n'
import { DecideButtons, openOriginal, useSender, useVerdict } from '../../parts/received'
import { type ReceivedGroup, receivedGroups } from '../../parts/received-data'
import { act, useLatest } from '../../shell/data'
import { needsLinks } from '../tasks/guide'
import { SettingsRow, SettingsSection } from './parts'

const ISSUE_URL = 'https://github.com/VMS-Holdings/tting-task-manager/issues/new?title=Task%20MCP%3A%20'
const SUPPORTED = 'Notion · Mail · GitHub · Linear · Jira · Trello · KakaoTalk · Microsoft Teams'

const MAIL: MsgKey = 'settings.task_mcp.rule_mail'
/** 소스마다 할 일로 들어오는 것 */
export const TASK_RULES: Record<string, MsgKey> = {
  linear: 'settings.task_mcp.rule_linear',
  jira: 'settings.task_mcp.rule_issue',
  github: 'settings.task_mcp.rule_github',
  trello: 'settings.task_mcp.rule_trello',
  notion: 'settings.task_mcp.rule_notion',
  figma: 'settings.task_mcp.rule_figma',
  slack: 'settings.task_mcp.rule_slack',
  kakaotalk: 'settings.task_mcp.rule_kakaotalk',
  teams: 'settings.task_mcp.rule_teams',
  imap: MAIL,
  gmail: MAIL,
  outlook: MAIL,
}

export const taskAccounts = (connections: AccountConnection[], rows: TaskMcp[]): { connection: AccountConnection; source: string; row: TaskMcp }[] =>
  connections.flatMap((c) =>
    c.accounts.flatMap((a) => {
      const row = rows.find((r) => r.account === a.name)
      return row && a.source ? [{ connection: c, source: a.source, row }] : []
    }),
  )

/** 연결한 계정 하나를 부르는 말: 서비스 · 워크스페이스와 사람 · 사용자가 지은 이름 */
export function AccountLabel({ connection: c, service, children }: { connection: AccountConnection; service: string; children?: React.ReactNode }) {
  const t = useT()
  const who = c.identity ?? c.name
  // 앱이 지은 이름(「Linear」 · 「Linear Acme」)은 앞의 둘과 같은 말이라 적지 않는다
  const own = !who.includes(c.name.replace(service, '').trim())
  return (
    <span className="flex min-w-0 items-center gap-2">
      <Badge tone="outline">{service}</Badge>
      <span className="truncate font-medium">{c.method === 'local_app' ? t('settings.connections.on_this_computer', { name: who }) : who}</span>
      {own ? <span className="shrink-0 text-meta text-ink2">{c.name}</span> : null}
      {children}
    </span>
  )
}

/** 할 일로 쓸 계정을 고르는 곳. 같은 서비스의 계정이 여럿이면 계정마다 켠다 */
export function TaskMcpSection({
  connections,
  rows,
  service,
  onChanged,
}: {
  connections: AccountConnection[] | undefined
  rows: TaskMcp[]
  service: (c: AccountConnection) => string
  onChanged: () => void
}) {
  const t = useT()
  const usable = taskAccounts(connections ?? [], rows)
  const custom = (connections ?? []).filter((c) => c.provider === 'custom')
  return (
    <SettingsSection title={t('settings.task_mcp.title')} description={t('settings.task_mcp.hint')}>
      {connections && usable.length === 0 ? <SettingsRow hint={t('settings.task_mcp.none')} /> : null}
      {usable.map(({ connection, source, row }) => (
        <TaskMcpRow key={row.account} row={row} source={source} connection={connection} service={service(connection)} onChanged={onChanged} />
      ))}
      {custom.map((c) => (
        <SettingsRow key={c.key} htmlFor={`task-mcp-${c.key}`} label={<AccountLabel connection={c} service={service(c)} />} hint={t('settings.task_mcp.unsupported')}>
          <Switch id={`task-mcp-${c.key}`} checked={false} disabled />
        </SettingsRow>
      ))}
      <SettingsRow label={t('settings.task_mcp.more')} hint={t('settings.task_mcp.more_hint', { services: SUPPORTED })}>
        <Button size="sm" variant="secondary" onClick={() => void openUrl(ISSUE_URL)}>
          <ExternalLink />
          {t('settings.task_mcp.open_issue')}
        </Button>
      </SettingsRow>
    </SettingsSection>
  )
}

export function TaskMcpRow({ row, source, connection: c, service, onChanged }: { row: TaskMcp; source: string; connection: AccountConnection; service: string; onChanged: () => void }) {
  const t = useT()
  const workspaces = useLatest('workspaces.list', {}, { scopes: ['settings', 'projects'] }).data?.items ?? []
  const [editing, setEditing] = React.useState(false)
  const [listing, setListing] = React.useState(false)
  const [busy, setBusy] = React.useState(false)
  const stale = c.status !== 'connected'
  const unread = needsLinks(row)
  const rule = TASK_RULES[source]
  const lastRead = row.last ? t('settings.task_mcp.status', { count: row.open, when: ago(row.last.at) }) : t('settings.task_mcp.reading')
  const state = unread ? t('settings.task_mcp.links_first') : lastRead
  const who = [service, c.identity ?? c.name].join(' · ')
  const toggle = async (enabled: boolean) => {
    if (enabled && row.needs_links && row.links.length === 0) return setEditing(true)
    if (await act('task_mcp.set', { account: row.account, enabled })) onChanged()
  }
  const read = async () => {
    setBusy(true)
    await act('task_mcp.sync', { account: row.account })
    setBusy(false)
    onChanged()
  }
  const id = `task-mcp-${row.account}`
  return (
    <SettingsRow
      data-task-mcp={row.account}
      htmlFor={id}
      label={<AccountLabel connection={c} service={service}>{stale ? <Badge tone="warn">{tKey(`settings.connections.status_${c.status}`)}</Badge> : null}</AccountLabel>}
      hint={
        <span className="flex flex-col gap-0.5">
          {rule ? <span>{t(rule)}</span> : null}
          {row.enabled ? <span>{state}</span> : null}
          {row.enabled && row.last?.error ? <ErrorLine>{row.last.error}</ErrorLine> : null}
        </span>
      }
    >
      {row.enabled ? (
        <>
          {row.judges ? (
            <Button size="sm" variant={row.unsure ? 'secondary' : 'ghost'} onClick={() => setListing(true)}>
              {row.unsure ? t('settings.task_mcp.to_check', { count: row.unsure }) : t('settings.task_mcp.received')}
            </Button>
          ) : null}
          {unread ? (
            <Button size="sm" variant="accent" onClick={() => setEditing(true)}>
              {t('settings.task_mcp.add_links')}
            </Button>
          ) : row.last || stale ? (
            <IconButton size="sm" label={t('settings.task_mcp.read_now')} disabled={busy || stale} onClick={() => void read()}>
              <RefreshCw />
            </IconButton>
          ) : (
            <Spinner label={t('settings.task_mcp.reading')} className="size-4" />
          )}
          {row.needs_links || row.judges || workspaces.length > 1 ? (
            <IconButton size="sm" label={t('settings.task_mcp.edit')} onClick={() => setEditing(true)}>
              <Settings2 />
            </IconButton>
          ) : null}
        </>
      ) : null}
      <Switch id={id} checked={row.enabled} disabled={stale && !row.enabled} onCheckedChange={(on) => void toggle(on)} />
      {listing ? <ReceivedListDialog account={row.account} who={who} onClose={() => setListing(false)} onChanged={onChanged} /> : null}
      {editing ? (
        <TaskMcpDialog
          row={row}
          source={source}
          who={who}
          workspaces={workspaces.map((w) => w.name)}
          onClose={() => setEditing(false)}
          onSaved={() => {
            setEditing(false)
            onChanged()
          }}
        />
      ) : null}
    </SettingsRow>
  )
}

/** 받은 것 묶음의 이름. 「확인할 것」의 수는 연결 줄의 「확인할 것 N개」와 같다 */
const GROUPS: Record<ReceivedGroup, MsgKey> = {
  unsure: 'settings.task_mcp.list_to_check',
  pending: 'tasks.received_pending',
  settled: 'settings.task_mcp.list_settled',
}

/** 이 계정에서 받은 것 전부: AI 가 왜 그렇게 정했는지 보고 바꾼다 */
function ReceivedListDialog({ account, who, onClose, onChanged }: { account: string; who: string; onClose: () => void; onChanged: () => void }) {
  const t = useT()
  const verdict = useVerdict()
  const sender = useSender()
  const q = useLatest('task_mcp.received', { account }, { scopes: ['accounts'] })
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent width="lg" title={t('settings.task_mcp.received')} description={who} closeLabel={t('common.close')}>
        {q.error ? <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine> : null}
        {!q.data && !q.error ? <SkeletonList rows={4} /> : null}
        {q.data?.items.length === 0 ? <EmptyState compact title={t('settings.task_mcp.received_empty')} /> : null}
        {q.data?.items.length ? <p className="pb-2 text-meta text-ink2">{t('settings.task_mcp.received_hint')}</p> : null}
        <div className="flex flex-col gap-2">
          {receivedGroups(q.data?.items ?? []).map((g) => (
            <Section key={g.key} title={t(GROUPS[g.key])} count={g.items.length}>
              {g.items.map((r) => {
                const original = openOriginal(r)
                return (
                  <ListRow
                    key={r.id}
                    data-received={r.verdict}
                    interactive={false}
                    title={
                      <span title={r.text ?? undefined}>
                        {r.title}
                        {/* 제목이 문서 이름뿐이라 내용 첫 줄을 붙인다 */}
                        {r.event && r.text ? <span className="ml-2 font-normal text-ink2">{r.text.split('\n', 1)[0]}</span> : null}
                      </span>
                    }
                    subtitle={[...sender(r), ago(r.at), verdict(r)].filter(Boolean).join(' · ')}
                    actions={
                      <>
                        {original ? (
                          <IconButton size="sm" label={t('tasks.received_original')} onClick={original}>
                            <ExternalLink />
                          </IconButton>
                        ) : null}
                        <DecideButtons
                          id={r.id}
                          verdict={r.verdict}
                          onDecided={() => {
                            q.reload()
                            onChanged()
                          }}
                        />
                      </>
                    }
                  />
                )
              })}
            </Section>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}

function TaskMcpDialog({
  row,
  source,
  who,
  workspaces,
  onClose,
  onSaved,
}: {
  row: TaskMcp
  source: string
  who: string
  workspaces: string[]
  onClose: () => void
  onSaved: () => void
}) {
  const t = useT()
  // 고친 칸만 보낸다. 고치지 않은 칸은 늘 서버 값을 보인다
  const [edited, setEdited] = React.useState<{ links?: string; criteria?: string; workspace?: string }>({})
  const links = edited.links ?? row.links.join('\n')
  const criteria = edited.criteria ?? row.criteria ?? ''
  const workspace = edited.workspace ?? row.workspace ?? workspaces[0] ?? ''
  const [busy, setBusy] = React.useState(false)
  const list = links.split('\n').flatMap((l) => l.trim() || [])
  const notion = source === 'notion'
  const save = async () => {
    setBusy(true)
    const { links: _, ...rest } = edited
    const r = await act('task_mcp.set', { account: row.account, enabled: true, ...rest, ...(edited.links === undefined ? {} : { links: list }) })
    setBusy(false)
    if (r) onSaved()
  }
  const linksField = (
    <Field
      label={t(notion ? 'settings.task_mcp.links_notion' : 'settings.task_mcp.links_figma')}
      hint={t(notion ? 'settings.task_mcp.links_notion_hint' : 'settings.task_mcp.links_figma_hint')}
      htmlFor="task-mcp-links"
    >
      <Textarea id="task-mcp-links" rows={notion ? 2 : 4} value={links} onChange={(e) => setEdited({ ...edited, links: e.target.value })} />
    </Field>
  )
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.task_mcp.edit')}
        description={who}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={busy || (row.needs_links && list.length === 0)} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-4">
          {row.needs_links ? linksField : null}
          {row.judges ? (
            <Field label={t('settings.task_mcp.criteria')} hint={t('settings.task_mcp.criteria_hint')} htmlFor="task-mcp-criteria">
              <Textarea id="task-mcp-criteria" rows={4} value={criteria} placeholder={t('settings.task_mcp.criteria_example')} onChange={(e) => setEdited({ ...edited, criteria: e.target.value })} />
            </Field>
          ) : null}
          {notion ? linksField : null}
          {notion ? <p className="text-meta text-ink2">{t('settings.task_mcp.notion_inbox')}</p> : null}
          {workspaces.length > 1 ? (
            <Field label={t('settings.task_mcp.workspace')} htmlFor="task-mcp-workspace">
              <Select id="task-mcp-workspace" value={workspace} onValueChange={(w) => setEdited({ ...edited, workspace: w })} options={workspaces.map((w) => ({ value: w, label: w }))} />
            </Field>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  )
}
