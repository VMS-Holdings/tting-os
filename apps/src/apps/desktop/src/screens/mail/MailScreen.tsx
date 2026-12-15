// Mail: 보낼 메일(초안) · 받은 메일 · 보낸 메일. AI 가 쓴 초안도 여기서 사람이 보고 눌러야 나간다. 받은 메일은 「할 일로」 만들 수 있다.
import { Badge, Button, EmptyState, ErrorLine, Input, ListRow, ScrollArea, Sheet, SheetContent, SkeletonList, Tabs, TabsContent, TabsList, TabsTrigger } from '@tting-os/ui'
import { Inbox, ListPlus, Mail, PenLine, Reply, Search } from 'lucide-react'
import * as React from 'react'
import { Screen } from '../../parts/screen'
import type { MailAccount, MailRow, ReceivedMail } from '../../api-types'
import { ago, t as tt, useT } from '../../i18n'
import { StatusIcon } from '../../parts/task'
import { ToTaskDialog } from '../../parts/to-task'
import { useLatest } from '../../shell/data'
import { CONNECTIONS, go, type ScreenProps, taskRoute } from '../../shell/nav'
import { addressLine, people } from './address'
import { Composer, type Compose } from './Composer'

/** 할 일 본문: 보낸 사람 · 원문 주소 · 메일 글 앞부분 */
const BODY_MAX = 4000
function taskBody(m: ReceivedMail): string {
  const head = [m.meta.from ? tt('mail.sender', { name: addressLine([m.meta.from]) }) : '', m.url ?? ''].filter(Boolean).join('\n')
  return [head, (m.body ?? '').slice(0, BODY_MAX)].filter(Boolean).join('\n\n')
}

export default function MailScreen({ route, active }: ScreenProps) {
  const t = useT()
  const [tab, setTab] = React.useState('drafts')
  const [q, setQ] = React.useState('')
  const [compose, setCompose] = React.useState<Compose | null>(null)
  const [reading, setReading] = React.useState<ReceivedMail | null>(null)
  const [toTask, setToTask] = React.useState<ReceivedMail | null>(null)
  // 할 일의 원문 링크(`#/mail?tab=received&key=<id>`)로 오면 그 메일을 연다
  const linked = useLatest('mail.read', { id: route.key ?? '' }, { active, skip: !route.key })
  React.useEffect(() => {
    if (route.tab === 'received' || route.tab === 'sent' || route.tab === 'drafts') setTab(route.tab)
  }, [route.tab])
  React.useEffect(() => {
    if (route.key && linked.data?.id === route.key) setReading(linked.data)
  }, [route.key, linked.data])
  const closeReading = () => {
    setReading(null)
    if (route.key) go({ screen: 'mail', tab: 'received' })
  }
  const query = React.useDeferredValue(q.trim())
  const accounts = useLatest('mail.accounts', {}, { active, scopes: ['accounts'] })
  const list = useLatest('mail.list', {}, { active, scopes: ['outputs', 'accounts'] })
  const received = useLatest('mail.received', query ? { q: query } : {}, { active: active && tab === 'received', scopes: ['memory'] })
  const senders = accounts.data?.items ?? []
  const rows = list.data?.items ?? []
  const drafts = rows.filter((r) => r.state !== 'sent')
  const sent = rows.filter((r) => r.state === 'sent')
  const canSend = senders.some((a) => a.write)
  const unconnected = !!accounts.data && !senders.length && !!list.data && !rows.length

  return (
    <Tabs value={tab} onValueChange={setTab} className="flex min-h-0 flex-1 flex-col">
      <Screen
        head="new"
        title={t('mail.title')}
        actions={
          <Button disabled={!canSend} onClick={() => setCompose({})}>
            <PenLine />
            {t('mail.new')}
          </Button>
        }
        lead={
          <TabsList className="border-b-0">
            <TabsTrigger value="drafts" count={drafts.length}>
              {t('mail.tab_drafts')}
            </TabsTrigger>
            <TabsTrigger value="received">{t('mail.tab_received')}</TabsTrigger>
            <TabsTrigger value="sent">{t('mail.tab_sent')}</TabsTrigger>
          </TabsList>
        }
      >
      {unconnected ? (
        <EmptyState
          className="flex-1"
          icon={<Mail />}
          title={t('mail.unconnected')}
          description={t('mail.no_connection')}
          action={
            <Button variant="primary" onClick={() => go(CONNECTIONS)}>
              {t('mail.open_connections')}
            </Button>
          }
        />
      ) : (
      <ScrollArea className="flex-1">
        <div className="mx-auto flex max-w-page-read flex-col gap-3 p-6">
          {accounts.data && !canSend ? <NoSender senders={senders} /> : null}
          {list.error && !list.data ? (
            <ErrorLine onRetry={list.reload} retryLabel={t('common.retry')}>
              {list.error}
            </ErrorLine>
          ) : null}
          <TabsContent value="drafts">
            <MailList rows={drafts} loading={!list.data && !list.error} empty={t('mail.drafts_empty')} hint={t('mail.drafts_empty_hint')} onOpen={(row) => setCompose({ row })} />
          </TabsContent>
          <TabsContent value="received" className="flex flex-col gap-3">
            <Input icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('mail.search')} aria-label={t('mail.search')} />
            {received.error ? (
              <ErrorLine onRetry={received.reload} retryLabel={t('common.retry')}>
                {received.error}
              </ErrorLine>
            ) : null}
            {!received.data && !received.error ? <SkeletonList rows={5} /> : null}
            {route.key && linked.error ? <ErrorLine>{linked.error}</ErrorLine> : null}
            {received.data?.items.length === 0 ? <EmptyState icon={<Inbox />} title={t('mail.received_empty')} /> : null}
            <div>
              {received.data?.items.map((m) => (
                <ListRow
                  key={m.id}
                  title={m.title || t('mail.no_subject')}
                  subtitle={[m.meta.from ? people([m.meta.from]) : '', m.account].filter(Boolean).join(' · ')}
                  meta={ago(m.created_at)}
                  actions={
                    <Button size="sm" variant="ghost" data-testid="mail-to-task" onClick={() => setToTask(m)}>
                      <ListPlus />
                      {t('tasks.to_task')}
                    </Button>
                  }
                  onClick={() => setReading(m)}
                />
              ))}
            </div>
          </TabsContent>
          <TabsContent value="sent">
            <MailList rows={sent} loading={!list.data && !list.error} empty={t('mail.sent_empty')} onOpen={(row) => setCompose({ row })} />
          </TabsContent>
        </div>
      </ScrollArea>
      )}
      {reading ? (
        <ReadSheet
          mail={reading}
          canReply={senders.some((a) => a.write && a.name === reading.account)}
          active={active}
          onClose={closeReading}
          onOpenTask={(ref) => {
            setReading(null)
            go(taskRoute(ref))
          }}
          onToTask={() => setToTask(reading)}
          onReply={() => {
            closeReading()
            setCompose({ reply: reading })
          }}
        />
      ) : null}
      {toTask ? (
        <ToTaskDialog
          from={{ kind: 'mail', id: toTask.id }}
          title={toTask.title ?? ''}
          body={taskBody(toTask)}
          about={[toTask.meta.from ? t('mail.sender', { name: people([toTask.meta.from]) }) : '', toTask.title || t('mail.no_subject')].filter(Boolean).join(' · ')}
          onClose={() => setToTask(null)}
        />
      ) : null}
      {compose ? <Composer key={compose.row?.id ?? compose.reply?.id ?? 'new'} target={compose} senders={senders} onClose={() => setCompose(null)} /> : null}
      </Screen>
    </Tabs>
  )
}

/** 보낼 수 있는 연결이 없거나 모두 꺼져 있다 */
function NoSender({ senders }: { senders: MailAccount[] }) {
  const t = useT()
  return (
    <div className="flex items-center gap-3 rounded-lg border border-line bg-panel px-4 py-3">
      <p className="min-w-0 flex-1 text-sub text-ink">{senders.length ? t('mail.send_off') : t('mail.no_connection')}</p>
      <Button size="sm" onClick={() => go(CONNECTIONS)}>
        {t('mail.open_connections')}
      </Button>
    </div>
  )
}

function MailList({ rows, loading, empty, hint, onOpen }: { rows: MailRow[]; loading: boolean; empty: string; hint?: string; onOpen: (r: MailRow) => void }) {
  const t = useT()
  if (loading) return <SkeletonList rows={4} />
  if (rows.length === 0) return <EmptyState icon={<Mail />} title={empty} description={hint} />
  return (
    <>
      {rows.map((r) => (
        <ListRow
          key={r.id}
          title={
            <span className="flex min-w-0 items-center gap-2">
              <span className="truncate">{r.subject || t('mail.no_subject')}</span>
              {r.author !== 'app' && r.state !== 'sent' ? <Badge tone="accent">{t('mail.by_ai')}</Badge> : null}
              {r.state === 'sending' ? <Badge>{t('mail.sending')}</Badge> : null}
              {r.uncertain && r.state === 'failed' ? <Badge tone="danger">{t('mail.uncertain')}</Badge> : null}
              {r.error && r.state === 'held' ? <Badge tone="warn">{t('mail.not_sent')}</Badge> : null}
            </span>
          }
          subtitle={[people([...r.to, ...r.cc, ...r.bcc]) || t('mail.no_recipient'), r.connection].join(' · ')}
          meta={ago(r.sent_at ?? r.created_at)}
          onClick={() => onOpen(r)}
        />
      ))}
    </>
  )
}

function ReadSheet({
  mail: m,
  canReply,
  active,
  onClose,
  onReply,
  onToTask,
  onOpenTask,
}: {
  mail: ReceivedMail
  canReply: boolean
  active: boolean
  onClose: () => void
  onReply: () => void
  onToTask: () => void
  onOpenTask: (ref: string) => void
}) {
  const t = useT()
  const made = useLatest('app.made_from', { kind: 'mail', key: m.id }, { active, scopes: ['tasks'] }).data?.items ?? []
  return (
    <Sheet open onOpenChange={(o) => !o && onClose()}>
      <SheetContent
        title={m.title || t('mail.no_subject')}
        description={[m.account, ago(m.created_at)].filter(Boolean).join(' · ')}
        closeLabel={t('common.close')}
        width="lg"
        footer={
          <div className="flex items-center justify-end gap-3">
            {canReply ? null : <span className="min-w-0 flex-1 text-meta text-ink2">{t('mail.reply_off')}</span>}
            <Button onClick={onToTask} data-testid="mail-to-task">
              <ListPlus />
              {t('tasks.to_task')}
            </Button>
            <Button variant="primary" disabled={!canReply} onClick={onReply}>
              <Reply />
              {t('mail.reply')}
            </Button>
          </div>
        }
      >
        <ScrollArea className="flex-1">
          <div className="flex flex-col gap-4 p-4">
            <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sub">
              <dt className="text-ink2">{t('mail.from')}</dt>
              <dd className="min-w-0 break-words text-ink select-text">{m.meta.from ? addressLine([m.meta.from]) : ''}</dd>
              <dt className="text-ink2">{t('mail.to')}</dt>
              <dd className="min-w-0 break-words text-ink select-text">{addressLine(m.meta.to ?? [])}</dd>
              {m.meta.cc?.length ? (
                <>
                  <dt className="text-ink2">{t('mail.cc')}</dt>
                  <dd className="min-w-0 break-words text-ink select-text">{addressLine(m.meta.cc)}</dd>
                </>
              ) : null}
            </dl>
            {made.length ? (
              <section aria-label={t('tasks.made_here')} data-testid="made-tasks" className="rounded-lg border border-line p-1">
                <h3 className="px-3 pt-1.5 text-meta font-semibold text-ink2">{t('tasks.made_here')}</h3>
                {made.map((i) => (
                  <ListRow key={i.ref} leading={<StatusIcon status={i.status} />} title={i.title ?? i.ref} onClick={() => onOpenTask(i.ref)} />
                ))}
              </section>
            ) : null}
            <p className="text-sub break-words whitespace-pre-wrap text-ink select-text">{m.body}</p>
          </div>
        </ScrollArea>
      </SheetContent>
    </Sheet>
  )
}

