// 할 일이 하나도 없을 때 보드 자리에 나온다: 할 일을 가져올 서비스를 이 화면에서 연결하고, 연결한 계정은 읽는 중인지 · 가져올 것이 없는지 보인다.
import { Button, ErrorLine, SkeletonList } from '@tting-task-manager/ui'
import { Plus } from 'lucide-react'
import * as React from 'react'
import { type MsgKey, tKey, useT } from '../../i18n'
import { failureOf, LoginFailed, loginOf, LoginWaiting, useWaiting } from '../../parts/login-wait'
import { sourceName } from '../../parts/task-source'
import { shellAction } from '../../shell/actions'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { useConnectFlow } from '../settings/connect-flow'
import { inBrowser, type Way, waysOf } from '../settings/ConnectDialog'
import { LocalService } from '../settings/LocalApps'
import { SettingsRow, SettingsSection } from '../settings/parts'
import { TASK_RULES, taskAccounts, TaskMcpRow } from '../settings/TaskMcp'
import { useSettings } from '../settings/useSettings'
import { type GuideState, guideState } from './guide'

/** 서비스를 보이는 차례. 여기 없는 것은 뒤에 붙는다 */
const ORDER = ['linear', 'notion', 'github', 'jira', 'trello', 'figma', 'mail', 'slack', 'teams', 'kakaotalk']
const rank = (id: string) => (ORDER.indexOf(id) + ORDER.length + 1) % (ORDER.length + 1)
const READING_POLL_MS = 5_000

const TITLE: Record<GuideState, MsgKey> = {
  connect: 'tasks.guide_connect',
  reading: 'tasks.guide_reading',
  failed: 'tasks.guide_failed',
  elsewhere: 'tasks.guide_elsewhere',
  none: 'tasks.guide_none',
}
const BODY: Record<GuideState, MsgKey> = {
  connect: 'tasks.guide_connect_desc',
  reading: 'tasks.guide_reading_desc',
  failed: 'tasks.guide_failed_desc',
  elsewhere: 'tasks.guide_elsewhere_desc',
  none: 'tasks.guide_none_desc',
}

export function TaskGuide({ active }: { active: boolean }) {
  const t = useT()
  const { data: settings } = useSettings()
  const catalog = useLatest('accounts.catalog', {}, { active, scopes: ['accounts'] })
  const list = useLatest('accounts.list', {}, { active, scopes: ['accounts'] })
  const [pollMs, setPollMs] = React.useState<number>()
  const tasks = useLatest('task_mcp.list', {}, { active, scopes: ['accounts', 'tasks'], pollMs })
  const rows = tasks.data?.items ?? []
  const state = guideState(rows)
  React.useEffect(() => setPollMs(state === 'reading' ? READING_POLL_MS : undefined), [state])

  const mac = (settings?.platform ?? 'macos').startsWith('macos')
  const connections = list.data?.items ?? []
  const ways = waysOf(catalog.data?.items ?? []).filter((w) => w.setup.task_source && (mac || w.provider !== 'kakaotalk'))
  const mails = ways.filter((w) => w.setup.kind === 'mail')
  const logins = useWaiting(list.data?.logins)
  const reload = () => {
    catalog.reload()
    list.reload()
    tasks.reload()
  }
  const flow = useConnectFlow({ ways, mails, connections: list.data, onRecheck: catalog.reload, onChanged: reload })

  const used = (w: Way) => connections.some((c) => c.provider === w.provider && c.setup === w.setup.id)
  const linked = taskAccounts(connections, rows)
  const rest: { id: string; way: Way | null }[] = ways.filter((w) => w.setup.kind !== 'mail' && !used(w)).map((way) => ({ id: way.setup.task_source!, way }))
  // 메일은 서비스가 여럿이라 한 줄로 두고 연결 창에서 고른다
  if (mails.length && !mails.some(used)) rest.push({ id: 'mail', way: null })
  rest.sort((a, b) => rank(a.id) - rank(b.id))
  const nameOf = (provider: string, setup: string | null) => {
    const key = ways.find((w) => w.provider === provider && w.setup.id === setup)?.setup.name_key
    return key ? tKey(key) : provider
  }
  const error = catalog.error ?? list.error ?? tasks.error
  const loaded = catalog.data && list.data && tasks.data

  const connect = (first: boolean, open: () => void, again = false) => (
    <Button size="sm" variant={first && !linked.length ? 'primary' : 'secondary'} onClick={open}>
      {again ? t('common.retry') : t('settings.connections.connect')}
    </Button>
  )
  const service = ({ id, way: w }: (typeof rest)[number], i: number) => {
    if (!w)
      return (
        <SettingsRow inline key={id} data-service={id} label={t('settings.connections.mail')} hint={t(TASK_RULES.imap!)}>
          {connect(i === 0, () => flow.open({ kind: 'mail' }))}
        </SettingsRow>
      )
    const rule = TASK_RULES[id]
    const hint = rule && t(rule)
    if (w.setup.auth === 'local_app') return <LocalService inline key={id} way={w} connection={undefined} hint={hint} onConnected={reload} />
    const waiting = inBrowser(w.setup) ? loginOf(logins, { provider: w.provider }) : undefined
    // 방금 실패한 로그인은 설명 자리에 이유를 보이고 단추가 「다시 시도」가 된다
    const failed = waiting || !inBrowser(w.setup) ? undefined : failureOf(list.data?.failures, { provider: w.provider })
    return (
      <SettingsRow inline key={id} data-service={id} label={id === 'jira' ? sourceName(id) : tKey(w.setup.name_key)} hint={failed ? <LoginFailed failure={failed} /> : hint}>
        {waiting ? <LoginWaiting login={waiting} /> : connect(i === 0, () => flow.open({ provider: w.provider, setup: w.setup.id }), !!failed)}
      </SettingsRow>
    )
  }

  return (
    <div data-testid="tasks-guide" data-state={state} className="min-h-0 flex-1 overflow-y-auto px-screen-x pt-6 pb-float-clear">
      <div className="mx-auto flex max-w-page-read flex-col gap-4">
        {error && !loaded ? (
          <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {error}
          </ErrorLine>
        ) : null}
        {!loaded ? (
          error ? null : <SkeletonList rows={6} />
        ) : (
          <>
            <div className="flex flex-col gap-1">
              <h2 className="text-body font-semibold text-ink">{t(TITLE[state])}</h2>
              <p className="text-sub text-ink2">{t(BODY[state])}</p>
            </div>
            {linked.length ? (
              <SettingsSection>
                {linked.map(({ connection, source, row }) => (
                  <TaskMcpRow key={row.account} row={row} source={source} connection={connection} service={nameOf(connection.provider, connection.setup)} onChanged={tasks.reload} />
                ))}
              </SettingsSection>
            ) : null}
            {rest.length ? <SettingsSection title={linked.length ? t('tasks.guide_more') : undefined}>{rest.map(service)}</SettingsSection> : null}
          </>
        )}
        <div className="flex flex-wrap items-center gap-2 text-sub text-ink2">
          <span>{t('tasks.guide_write')}</span>
          <Button size="sm" variant="ghost" onClick={() => shellAction('new_task')}>
            <Plus />
            {t('tasks.first_task')}
          </Button>
          <span className="flex-1" />
          <Button size="sm" variant="ghost" onClick={() => go({ screen: 'help', tab: 'docs', doc: 'get-tasks' })}>
            {t('tasks.guide_docs')}
          </Button>
        </div>
      </div>
      {flow.dialogs}
    </div>
  )
}
