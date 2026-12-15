// Mail: 보낼 메일(초안) · 받은 메일 · 보낸 메일. AI 가 쓴 초안도 여기서 사람이 보고 눌러야 나간다.
import { Badge, Button, EmptyState, ErrorLine, Input, ListRow, ScrollArea, Sheet, SheetContent, SkeletonList, Tabs, TabsContent, TabsList, TabsTrigger } from '@tting-os/ui'
import { Inbox, Mail, PenLine, Reply, Search } from 'lucide-react'
import * as React from 'react'
import { ScreenHeader } from '../../parts/screen-header'
import type { MailAccount, MailRow, ReceivedMail } from '../../api-types'
import { ago, useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { CONNECTIONS, go, type ScreenProps } from '../../shell/nav'
import { addressLine, people } from './address'
import { Composer, type Compose } from './Composer'

export default function MailScreen({ active }: ScreenProps) {
  const t = useT()
  const [tab, setTab] = React.useState('drafts')
  const [q, setQ] = React.useState('')
  const [compose, setCompose] = React.useState<Compose | null>(null)
  const [reading, setReading] = React.useState<ReceivedMail | null>(null)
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
      <ScreenHeader
        title={t('mail.title')}
        actions={
          <Button disabled={!canSend} onClick={() => setCompose({})}>
            <PenLine />
            {t('mail.new')}
          </Button>
        }
        tabs={
          <TabsList>
            <TabsTrigger value="drafts" count={drafts.length}>
              {t('mail.tab_drafts')}
            </TabsTrigger>
            <TabsTrigger value="received">{t('mail.tab_received')}</TabsTrigger>
            <TabsTrigger value="sent">{t('mail.tab_sent')}</TabsTrigger>
          </TabsList>
        }
      />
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
            {received.data?.items.length === 0 ? <EmptyState icon={<Inbox />} title={t('mail.received_empty')} /> : null}
            <div>
              {received.data?.items.map((m) => (
                <ListRow
                  key={m.id}
                  title={m.title || t('mail.no_subject')}
                  subtitle={[m.meta.from ? people([m.meta.from]) : '', m.account].filter(Boolean).join(' · ')}
                  meta={ago(m.created_at)}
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
          onClose={() => setReading(null)}
          onReply={() => {
            setReading(null)
            setCompose({ reply: reading })
          }}
        />
      ) : null}
      {compose ? <Composer key={compose.row?.id ?? compose.reply?.id ?? 'new'} target={compose} senders={senders} onClose={() => setCompose(null)} /> : null}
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

function ReadSheet({ mail: m, canReply, onClose, onReply }: { mail: ReceivedMail; canReply: boolean; onClose: () => void; onReply: () => void }) {
  const t = useT()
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
            <p className="text-sub break-words whitespace-pre-wrap text-ink select-text">{m.body}</p>
          </div>
        </ScrollArea>
      </SheetContent>
    </Sheet>
  )
}

