// 연결을 Task MCP 로 켜기: 연결 행의 스위치 · 받은 것 · 볼 곳(링크) · 할 일 기준 · workspace 를 고르는 창 · 지원하는 서비스 안내.
import { Button, Dialog, DialogContent, EmptyState, ErrorLine, Field, IconButton, ListRow, Select, SkeletonList, Switch, Textarea } from '@tting-os/ui'
import { ExternalLink, RefreshCw, Settings2 } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { TaskMcp } from '../../api-types'
import { ago, type MsgKey, useT } from '../../i18n'
import { DecideButtons, useVerdict } from '../../parts/received'
import { act, useLatest } from '../../shell/data'
import { SettingsRow, SettingsSection } from './parts'

const ISSUE_URL = 'https://github.com/VMS-Holdings/tting-os/issues/new?title=Task%20MCP%3A%20'
const SUPPORTED = 'Notion · Slack · Mail · GitHub · Figma · Linear · Jira · Trello'

const MAIL: MsgKey = 'settings.task_mcp.rule_mail'
/** 소스마다 할 일로 들어오는 것 */
const RULES: Record<string, MsgKey> = {
  linear: 'settings.task_mcp.rule_linear',
  jira: 'settings.task_mcp.rule_issue',
  github: 'settings.task_mcp.rule_github',
  trello: 'settings.task_mcp.rule_trello',
  notion: 'settings.task_mcp.rule_notion',
  figma: 'settings.task_mcp.rule_figma',
  slack: 'settings.task_mcp.rule_slack',
  imap: MAIL,
  gmail: MAIL,
  outlook: MAIL,
}

function IssueButton() {
  const t = useT()
  return (
    <Button size="sm" variant="secondary" onClick={() => void openUrl(ISSUE_URL)}>
      <ExternalLink />
      {t('settings.task_mcp.open_issue')}
    </Button>
  )
}

export function TaskMcpSection() {
  const t = useT()
  return (
    <SettingsSection title={t('settings.task_mcp.title')} description={t('settings.task_mcp.hint')}>
      <SettingsRow label={t('settings.task_mcp.supported')} hint={SUPPORTED} />
      <SettingsRow label={t('settings.task_mcp.more')} hint={t('settings.task_mcp.more_hint')}>
        <IssueButton />
      </SettingsRow>
    </SettingsSection>
  )
}

/** 사용자 지정 MCP 는 무엇이 일인지 몰라 할 일로 만들지 못한다 */
export function TaskMcpUnsupported() {
  const t = useT()
  return (
    <div className="flex min-h-6 items-center justify-between gap-4 text-meta text-ink2">
      <span>{t('settings.task_mcp.unsupported')}</span>
      <IssueButton />
    </div>
  )
}

export function TaskMcpLine({ row, source, name, disabled, onChanged }: { row: TaskMcp; source: string; name: string; disabled: boolean; onChanged: () => void }) {
  const t = useT()
  const workspaces = useLatest('workspaces.list', {}, { scopes: ['settings', 'projects'] }).data?.items ?? []
  const [editing, setEditing] = React.useState(false)
  const [listing, setListing] = React.useState(false)
  const [busy, setBusy] = React.useState(false)
  const rule = RULES[source]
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
    <div className="flex flex-col gap-1" data-task-mcp={row.account}>
      <div className="flex min-h-6 items-center justify-between gap-4 text-meta text-ink2">
        <label htmlFor={id} className="min-w-0 flex-1">
          <span className="font-medium text-ink">{t('settings.task_mcp.title')}</span>
          {rule ? <span className="ml-2">{t(rule)}</span> : null}
        </label>
        {row.enabled ? (
          <span className="flex shrink-0 items-center gap-1">
            {row.judges ? (
              <Button size="sm" variant="ghost" onClick={() => setListing(true)}>
                {row.unsure ? t('settings.task_mcp.to_check', { count: row.unsure }) : t('settings.task_mcp.received')}
              </Button>
            ) : null}
            <span>{row.last ? t('settings.task_mcp.status', { count: row.open, when: ago(row.last.at) }) : t('settings.task_mcp.reading')}</span>
            <IconButton size="sm" label={t('settings.task_mcp.read_now')} disabled={busy || disabled} onClick={() => void read()}>
              <RefreshCw />
            </IconButton>
            {row.needs_links || row.judges || workspaces.length > 1 ? (
              <IconButton size="sm" label={t('settings.task_mcp.edit')} onClick={() => setEditing(true)}>
                <Settings2 />
              </IconButton>
            ) : null}
          </span>
        ) : null}
        <Switch id={id} checked={row.enabled} disabled={disabled} onCheckedChange={(on) => void toggle(on)} />
      </div>
      {row.enabled && row.last?.error ? <ErrorLine>{row.last.error}</ErrorLine> : null}
      {listing ? <ReceivedListDialog account={row.account} name={name} onClose={() => setListing(false)} onChanged={onChanged} /> : null}
      {editing ? (
        <TaskMcpDialog
          row={row}
          source={source}
          name={name}
          workspaces={workspaces.map((w) => w.name)}
          onClose={() => setEditing(false)}
          onSaved={() => {
            setEditing(false)
            onChanged()
          }}
        />
      ) : null}
    </div>
  )
}

/** 이 연결에서 받은 것 전부: AI 가 왜 그렇게 정했는지 보고 바꾼다 */
function ReceivedListDialog({ account, name, onClose, onChanged }: { account: string; name: string; onClose: () => void; onChanged: () => void }) {
  const t = useT()
  const verdict = useVerdict()
  const q = useLatest('task_mcp.received', { account }, { scopes: ['accounts'] })
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent width="lg" title={t('settings.task_mcp.received_title', { name })} description={t('settings.task_mcp.received_hint')} closeLabel={t('common.close')}>
        {q.error ? <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine> : null}
        {!q.data && !q.error ? <SkeletonList rows={4} /> : null}
        {q.data?.items.length === 0 ? <EmptyState compact title={t('settings.task_mcp.received_empty')} /> : null}
        <div className="flex flex-col">
          {q.data?.items.map((r) => (
            <ListRow
              key={r.id}
              data-received={r.verdict}
              interactive={false}
              title={<span title={r.text ?? undefined}>{r.title}</span>}
              subtitle={[r.from, ago(r.at), verdict(r)].filter(Boolean).join(' · ')}
              actions={
                <DecideButtons
                  id={r.id}
                  verdict={r.verdict}
                  onDecided={() => {
                    q.reload()
                    onChanged()
                  }}
                />
              }
            />
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}

function TaskMcpDialog({
  row,
  source,
  name,
  workspaces,
  onClose,
  onSaved,
}: {
  row: TaskMcp
  source: string
  name: string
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
  const figma = source === 'figma'
  const save = async () => {
    setBusy(true)
    const { links: _, ...rest } = edited
    const r = await act('task_mcp.set', { account: row.account, enabled: true, ...rest, ...(edited.links === undefined ? {} : { links: list }) })
    setBusy(false)
    if (r) onSaved()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.task_mcp.dialog_title', { name })}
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
          {row.needs_links ? (
            <Field
              label={t(figma ? 'settings.task_mcp.links_figma' : 'settings.task_mcp.links_notion')}
              hint={t(figma ? 'settings.task_mcp.links_figma_hint' : 'settings.task_mcp.links_notion_hint')}
              htmlFor="task-mcp-links"
            >
              <Textarea id="task-mcp-links" rows={4} value={links} onChange={(e) => setEdited({ ...edited, links: e.target.value })} />
            </Field>
          ) : null}
          {row.judges ? (
            <Field label={t('settings.task_mcp.criteria')} hint={t('settings.task_mcp.criteria_hint')} htmlFor="task-mcp-criteria">
              <Textarea id="task-mcp-criteria" rows={4} value={criteria} placeholder={t('settings.task_mcp.criteria_example')} onChange={(e) => setEdited({ ...edited, criteria: e.target.value })} />
            </Field>
          ) : null}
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
