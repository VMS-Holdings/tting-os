// 고정 자료: 메일. 보내기는 잠깐 뒤 보낸 것으로 바뀐다.
import type { MailAddr, MailRow, ReceivedMail } from '../api-types'
import { mailSenders } from './accounts'
import { EMPTY } from './data'
import { isMessage, sendMessage, takeMessage } from './kakaotalk'
import { FixtureError, type Handlers } from './types'
import { changed } from './changed'

const SEND_MS = 600
const iso = (hours: number) => new Date(Date.now() - hours * 3_600_000).toISOString()

const addr = (s: string): MailAddr => {
  const m = /^(.*)<([^>]+)>$/.exec(s.trim())
  const email = (m?.[2] ?? s).trim().toLowerCase()
  if (!/^[^\s@]+@[^\s@]+$/.test(email)) throw new FixtureError('invalid', `not an email address: ${s}`)
  return { email, name: m?.[1]?.trim().replaceAll('"', '') || null }
}

const row = (id: string, extra: Partial<MailRow>): MailRow => ({
  id,
  state: 'held',
  account: 'default_smtp',
  connection: 'Personal',
  from: { email: 'alex@naver.test', name: 'Alex' },
  to: [],
  cc: [],
  bcc: [],
  subject: '',
  body: '',
  reply_to: null,
  attachments: [],
  author: 'app',
  revision: `${id}-1`,
  uncertain: false,
  error: null,
  task_id: null,
  created_at: iso(1),
  sent_at: null,
  ...extra,
})

const STATE = {
  next: 10,
  rows: [
    row('mail-1', {
      author: 'agent',
      to: [{ email: 'mina@partner.test', name: 'Mina Park' }],
      cc: [{ email: 'sam@acme.test', name: 'Sam' }],
      subject: 'Re: Quote for the Q1 rollout',
      body: 'Hi Mina,\n\nThe attached quote covers the 40 seats we discussed. We can start on January 12.\n\nBest,\nAlex',
      reply_to: 'rm-1',
      attachments: [{ id: 'f1', name: 'quote-q1.pdf', mime: 'application/pdf', size: 184_320 }],
    }),
    row('mail-2', {
      state: 'failed',
      uncertain: true,
      to: [{ email: 'jun@acme.test', name: 'Jun' }],
      subject: 'Meeting notes',
      body: 'Notes from this morning are below.',
      error: { key: null, message: 'SMTP read: connection closed' },
      created_at: iso(4),
    }),
    row('mail-3', { state: 'sent', to: [{ email: 'lee@acme.test', name: 'Lee' }], subject: 'Lunch on Friday', body: 'Does 12:30 work?', created_at: iso(30), sent_at: iso(29) }),
  ],
}

if (EMPTY) STATE.rows.length = 0

/** 사람이 봐야 하는 메일 (사이드바 배지 · 오늘 화면 「내 차례」가 같은 것을 센다) */
export const waitingMails = (): MailRow[] => STATE.rows.filter((r) => r.state === 'held' || r.state === 'failed')

const RECEIVED: ReceivedMail[] = [
  {
    id: 'rm-1',
    title: 'Quote for the Q1 rollout',
    body: 'Hi Alex,\n\nCould you send the quote for 40 seats by Wednesday?\n\nMina',
    account: 'Personal',
    created_at: iso(3),
    url: 'https://mail.example.com/m/rm-1',
    meta: { from: { email: 'mina@partner.test', name: 'Mina Park' }, to: [{ email: 'alex@naver.test', name: 'Alex' }], cc: [] },
  },
  {
    id: 'rm-2',
    title: 'Photos from the weekend',
    body: 'The album link is ready. Tell me which ones you want printed.',
    account: 'Personal',
    created_at: iso(26),
    meta: { from: { email: 'jo@friends.test', name: 'Jo' }, to: [{ email: 'alex@naver.test', name: null }] },
  },
]

/** 받은 메일 하나 (「할 일로」 · 원문 열기) */
export function receivedMail(id: string): ReceivedMail {
  const m = RECEIVED.find((x) => x.id === id)
  if (!m) throw new FixtureError('not_found', `mail ${id}`)
  return m
}

const find = (id: string) => {
  const r = STATE.rows.find((x) => x.id === id)
  if (!r) throw new FixtureError('not_found', `mail ${id}`)
  return r
}
const touch = (r: MailRow) => {
  r.revision = `${r.id}-${STATE.next++}`
  changed('outputs')
  return r
}

export default {
  'mail.accounts': () => ({ items: mailSenders() }),
  'mail.list': () => ({ items: STATE.rows, waiting: waitingMails().length }),
  'mail.received': ({ q }) => ({ items: RECEIVED.filter((m) => !q || `${m.title} ${m.body} ${m.meta.from?.name}`.toLowerCase().includes(q.toLowerCase())) }),
  'mail.read': ({ id }) => receivedMail(id),
  'mail.save': ({ id, reply_to, account, to, cc = [], bcc = [], subject, body }) => {
    const sender = mailSenders().find((a) => a.account === account)
    if (!sender?.write) throw new FixtureError('forbidden', 'sending mail is off')
    const r = id ? find(id) : row(`mail-${STATE.next++}`, { reply_to: reply_to ?? null, created_at: iso(0) })
    Object.assign(r, { account: sender.account, connection: sender.name, from: sender.from, to: to.map(addr), cc: cc.map(addr), bcc: bcc.map(addr), subject, body, error: null })
    if (!id) STATE.rows.unshift(r)
    return touch(r)
  },
  'mail.attach': ({ id, name, mime, data }) => {
    const r = find(id)
    r.attachments = [...r.attachments, { id: `f${STATE.next++}`, name, mime, size: Math.round(data.length * 0.75) }]
    return touch(r)
  },
  'mail.detach': ({ id, file }) => {
    const r = find(id)
    r.attachments = r.attachments.filter((f) => f.id !== file)
    return touch(r)
  },
  'mail.discard': ({ id }) => {
    STATE.rows = STATE.rows.filter((r) => r.id !== id)
    changed('outputs')
    return null
  },
  'mail.mark_sent': ({ id }) => {
    Object.assign(find(id), { state: 'sent', uncertain: false, sent_at: iso(0) })
    changed('outputs')
    return null
  },
  'outputs.cancel': ({ id }) => {
    if (!isMessage(id)) throw new FixtureError('not_found', `output ${id}`)
    takeMessage(id)
    return null
  },
  'outputs.release': ({ id, revision }) => {
    if (isMessage(id)) {
      sendMessage(id)
      return { ok: true }
    }
    const r = find(id)
    if (revision !== r.revision) throw new FixtureError('conflict', 'the draft changed after it was shown')
    r.state = 'sending'
    changed('outputs')
    setTimeout(() => {
      Object.assign(r, { state: 'sent', uncertain: false, error: null, sent_at: iso(0) })
      changed('outputs')
    }, SEND_MS)
    return { ok: true }
  },
} satisfies Handlers
