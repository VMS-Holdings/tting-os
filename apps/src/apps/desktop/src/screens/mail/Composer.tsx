// 메일 쓰기 · 초안 확인. 보내기를 누르면 화면에 보이는 그대로(revision)만 나간다.
import { Button, ErrorLine, Field, IconButton, Input, ScrollArea, Select, Sheet, SheetContent, Textarea, toast } from '@tting-task-manager/ui'
import { Paperclip, Send, Trash2, X } from 'lucide-react'
import * as React from 'react'
import type { MailAccount, MailRow, ReceivedMail } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { act } from '../../shell/data'
import { addressLine, addressText, splitAddresses } from './address'

const ADDRESS_EXAMPLE = 'name@example.com'

/** row: 있는 초안 · 보낸 메일, reply: 받은 메일에 답장. 둘 다 없으면 새 메일 */
export interface Compose {
  row?: MailRow
  reply?: ReceivedMail
}

interface Form {
  account: string
  to: string
  cc: string
  bcc: string
  subject: string
  body: string
}

const fromRow = (r: MailRow): Form => ({ account: r.account, to: addressLine(r.to), cc: addressLine(r.cc), bcc: addressLine(r.bcc), subject: r.subject, body: r.body })

function start({ row, reply }: Compose, senders: MailAccount[]): Form {
  if (row) return fromRow(row)
  const on = senders.filter((a) => a.write)
  const account = (reply ? on.find((a) => a.name === reply.account) : on[0])?.account ?? ''
  const title = reply?.title ?? ''
  return {
    account,
    to: reply?.meta.from ? addressText(reply.meta.from) : '',
    cc: '',
    bcc: '',
    subject: reply ? (/^re:/i.test(title) ? title : `Re: ${title}`) : '',
    body: '',
  }
}

const base64 = (f: File): Promise<string> =>
  new Promise((ok, no) => {
    const r = new FileReader()
    r.onload = () => ok(String(r.result).replace(/^[^,]*,/, ''))
    r.onerror = () => no(r.error ?? new Error(f.name))
    r.readAsDataURL(f)
  })

const size = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`)

export function Composer({ target, senders, onClose }: { target: Compose; senders: MailAccount[]; onClose: () => void }) {
  const t = useT()
  const [row, setRow] = React.useState(target.row)
  const [form, setForm] = React.useState(() => start(target, senders))
  const [more, setMore] = React.useState(!!(form.cc || form.bcc))
  const [busy, setBusy] = React.useState(false)
  const file = React.useRef<HTMLInputElement>(null)
  const editable = !row || row.state === 'held'
  const reply = target.reply ?? (row?.reply_to ? row : undefined)
  const dirty = !row || JSON.stringify(form) !== JSON.stringify(fromRow(row))
  const options = senders.filter((a) => a.write || a.account === form.account)
  const set = (k: keyof Form) => (e: { target: { value: string } }) => setForm((f) => ({ ...f, [k]: e.target.value }))

  const save = async (): Promise<MailRow | undefined> => {
    if (row && !dirty) return row
    const saved = await act('mail.save', {
      ...(row ? { id: row.id } : {}),
      ...(target.reply && !row ? { reply_to: target.reply.id } : {}),
      account: form.account,
      to: splitAddresses(form.to),
      cc: splitAddresses(form.cc),
      bcc: splitAddresses(form.bcc),
      subject: form.subject,
      body: form.body,
    })
    if (!saved) return undefined
    // 화면에 없던 첨부가 생겼으면 보내지 않고 다시 보여 준다.
    const same = JSON.stringify(saved.attachments) === JSON.stringify(row?.attachments ?? [])
    setRow(saved)
    setForm(fromRow(saved))
    if (!same) toast(t('mail.changed'), { level: 'warn' })
    return same ? saved : undefined
  }

  const run = async (job: () => Promise<unknown>) => {
    setBusy(true)
    await job()
    setBusy(false)
  }

  const send = (again = false) =>
    run(async () => {
      const r = again ? row : await save()
      if (!r || !(await act('outputs.release', { id: r.id, revision: r.revision, ...(again ? { again } : {}) }))) return
      toast(t('mail.send_started'), { level: 'info' })
      onClose()
    })

  const keep = () =>
    run(async () => {
      if (!(await save())) return
      toast(t('mail.saved'), { level: 'ok' })
      onClose()
    })

  const attach = (files: FileList | null) =>
    run(async () => {
      let now = await save()
      for (const f of files ?? []) {
        if (!now) return
        now = await act('mail.attach', { id: now.id, name: f.name, mime: f.type, data: await base64(f) })
        if (now) setRow(now)
      }
    })

  const done = (method: 'mail.discard' | 'mail.mark_sent') =>
    run(async () => {
      if (row && !(await act(method, { id: row.id }))) return
      onClose()
    })

  const title = row?.state === 'sent' ? t('mail.tab_sent') : reply ? t('mail.reply') : row ? t('mail.draft') : t('mail.new')
  return (
    <Sheet open onOpenChange={(o) => !o && onClose()}>
      <SheetContent
        title={title}
        description={row && row.author !== 'app' && editable ? t('mail.review_ai') : undefined}
        closeLabel={t('common.close')}
        width="lg"
        footer={
          editable ? (
            <div className="flex items-center gap-2">
              <input
                ref={file}
                type="file"
                multiple
                hidden
                onChange={(e) => {
                  void attach(e.target.files).then(() => {
                    if (file.current) file.current.value = ''
                  })
                }}
              />
              <Button disabled={busy || !form.account} onClick={() => file.current?.click()}>
                <Paperclip />
                {t('mail.attach')}
              </Button>
              {row ? (
                <IconButton label={t('mail.discard')} disabled={busy} onClick={() => void done('mail.discard')}>
                  <Trash2 />
                </IconButton>
              ) : null}
              <div className="flex-1" />
              <Button disabled={busy || !form.account} onClick={() => void keep()}>
                {t('mail.save_draft')}
              </Button>
              <Button variant="primary" disabled={busy || !form.account || !`${form.to}${form.cc}${form.bcc}`.trim()} onClick={() => void send()}>
                <Send />
                {t('mail.send')}
              </Button>
            </div>
          ) : row?.state === 'failed' ? (
            <div className="flex flex-wrap items-center justify-end gap-2">
              <Button disabled={busy} onClick={() => void done('mail.discard')}>
                {t('mail.discard')}
              </Button>
              <Button disabled={busy} onClick={() => void done('mail.mark_sent')}>
                {t('mail.mark_sent')}
              </Button>
              <Button variant="primary" disabled={busy} onClick={() => void send(true)}>
                {t('mail.send_again')}
              </Button>
            </div>
          ) : undefined
        }
      >
        <ScrollArea className="flex-1">
          <div className="flex flex-col gap-4 p-4">
            {row?.state === 'failed' ? <ErrorLine>{t('mail.uncertain_body')}</ErrorLine> : null}
            {row?.error && row.state !== 'sent' ? <ErrorLine>{row.error.key ? tKey(row.error.key, row.error.vars) : row.error.message}</ErrorLine> : null}
            <Field label={t('mail.from')} htmlFor="mail-from">
              <Select
                id="mail-from"
                value={form.account}
                disabled={!editable || !!reply}
                onValueChange={(account) => setForm((f) => ({ ...f, account }))}
                options={options.map((a) => ({ value: a.account, label: a.from ? `${a.name} · ${a.from.email}` : a.name }))}
              />
            </Field>
            <Field label={t('mail.to')} htmlFor="mail-to">
              <Input id="mail-to" autoComplete="off" readOnly={!editable} value={form.to} onChange={set('to')} placeholder={ADDRESS_EXAMPLE} />
            </Field>
            {more ? (
              <>
                <Field label={t('mail.cc')} htmlFor="mail-cc">
                  <Input id="mail-cc" autoComplete="off" readOnly={!editable} value={form.cc} onChange={set('cc')} />
                </Field>
                <Field label={t('mail.bcc')} htmlFor="mail-bcc">
                  <Input id="mail-bcc" autoComplete="off" readOnly={!editable} value={form.bcc} onChange={set('bcc')} />
                </Field>
              </>
            ) : editable ? (
              <div>
                <Button size="sm" variant="ghost" onClick={() => setMore(true)}>
                  {t('mail.add_cc')}
                </Button>
              </div>
            ) : null}
            <Field label={t('mail.subject')} htmlFor="mail-subject">
              <Input id="mail-subject" autoComplete="off" readOnly={!editable} value={form.subject} onChange={set('subject')} />
            </Field>
            <Field label={t('mail.body')} htmlFor="mail-body">
              <Textarea id="mail-body" rows={14} readOnly={!editable} value={form.body} onChange={set('body')} />
            </Field>
            {row?.attachments.length ? (
              <ul aria-label={t('mail.attachments')} className="flex flex-col gap-1">
                {row.attachments.map((f) => (
                  <li key={f.id} className="flex items-center gap-2 rounded-md border border-line px-2.5 py-1.5 text-sub text-ink">
                    <Paperclip className="size-4 shrink-0 text-ink2" />
                    <span className="min-w-0 flex-1 truncate">{f.name}</span>
                    <span className="shrink-0 text-meta text-ink2">{size(f.size)}</span>
                    {editable ? (
                      <IconButton
                        label={t('mail.detach', { name: f.name })}
                        disabled={busy}
                        onClick={() =>
                          void run(async () => {
                            const now = await act('mail.detach', { id: row.id, file: f.id })
                            if (now) setRow(now)
                          })
                        }
                      >
                        <X />
                      </IconButton>
                    ) : null}
                  </li>
                ))}
              </ul>
            ) : null}
            {target.reply?.body ? (
              <blockquote className="border-l-2 border-line pl-3 text-sub break-words whitespace-pre-wrap text-ink2 select-text">{target.reply.body}</blockquote>
            ) : null}
          </div>
        </ScrollArea>
      </SheetContent>
    </Sheet>
  )
}
