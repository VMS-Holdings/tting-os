// 「내 차례」 한 줄의 글과 단추. 오늘 · heading · 작업 현황이 같이 쓴다. 도구 승인은 여기서 답하지 않고 그 방을 연다.
import { Button, IconButton } from '@tting-task-manager/ui'
import { X } from 'lucide-react'
import * as React from 'react'
import type { TurnItem, TurnKind } from '../api-types'
import { ago, type MsgKey, t, tKey } from '../i18n'
import { approvalTitle } from '../screens/rooms/approval'
import { act } from '../shell/data'
import { fromTarget, go } from '../shell/nav'
import { pushUndoRef } from '../shell/undo'
import { closeTurn, turnKey } from './closed-turns'
import { DecideButtons, ReceivedDialog } from './received'
import { sourceName } from './task'

export const TURN_SCOPES = ['tasks', 'runs', 'outputs', 'accounts', 'notices']

/** 승인 · 질문 · 결과 확인은 다른 화면과 같은 표시(LiveBadge)를 붙이고, 나머지는 무엇인지 글로 적는다 */
type Asked = Exclude<TurnKind, 'approval' | 'question' | 'result'>
export const isLive = (k: TurnKind): k is Exclude<TurnKind, Asked> => k === 'approval' || k === 'question' || k === 'result'
const KIND: Record<Exclude<Asked, 'message'>, MsgKey> = {
  finish: 'today.finish_ask',
  mail: 'today.turn_mail',
  reauth: 'today.turn_reauth',
  request: 'today.turn_request',
  intake: 'today.turn_intake',
}
const UNTITLED: Record<Exclude<TurnKind, 'message'>, MsgKey> = {
  approval: 'chat.untitled',
  question: 'tasks.untitled',
  result: 'tasks.untitled',
  finish: 'tasks.untitled',
  mail: 'today.turn_mail',
  reauth: 'today.turn_reauth',
  request: 'tasks.untitled',
  intake: 'tasks.untitled',
}

const receivedId = (i: TurnItem) => i.subject.slice('intake:'.length)

/** 글이 나갈 곳: `kakaotalk` · `slack` · `teams` · `figma` */
const outletOf = (i: TurnItem): string => i.subject.split(':')[0]!
export const serviceOf = (i: TurnItem): string => tKey(`server.provider.${outletOf(i)}`)

const MESSAGE = {
  kind: 'today.turn_message',
  title: 'today.turn_message_title',
  to: 'today.turn_message_to',
  send: 'mail.send',
  failed: 'today.turn_message_failed',
  uncertain: 'today.turn_message_uncertain',
} satisfies Record<string, MsgKey>
type Words = Record<keyof typeof MESSAGE, MsgKey>
const COMMENT: Words = {
  kind: 'today.turn_comment',
  title: 'today.turn_comment_title',
  to: 'today.turn_comment_to',
  send: 'today.turn_comment_post',
  failed: 'today.turn_comment_failed',
  uncertain: 'today.turn_comment_uncertain',
}
/** 메시지는 보내고, 댓글은 올린다 */
export const wordsOf = (i: TurnItem | undefined): Words => (i && outletOf(i) === 'figma' ? COMMENT : MESSAGE)
const kindOf = (i: TurnItem, of: Record<Exclude<Asked, 'message'>, MsgKey>, k: Asked): string => (k === 'message' ? t(wordsOf(i).kind, { service: serviceOf(i) }) : t(of[k]))

export const turnTitle = (i: TurnItem): string => i.title ?? (isLive(i.kind) ? t(UNTITLED[i.kind]) : kindOf(i, UNTITLED, i.kind))

export function turnDetail(i: TurnItem): string {
  const parts: (string | null)[] = isLive(i.kind) ? [] : [kindOf(i, KIND, i.kind)]
  // 설명이 없으면 도구 이름만 온다. 이름 그대로 보이지 않고 무엇을 묻는지로 바꾼다
  if (i.kind === 'approval' && i.detail) parts.push(/^[\w.-]+$/.test(i.detail) ? approvalTitle(i.detail, t) : i.detail)
  if (i.kind === 'request' && i.detail) parts.push(sourceName(i.detail.replace(/^plugin:/, '')))
  if (i.kind === 'intake') parts.push(i.detail ? sourceName(i.detail) : null, i.from ?? null)
  if (i.kind === 'mail') {
    if (i.detail) parts.push(t('today.turn_to', { names: i.detail }))
    if (i.author && i.author !== 'app') parts.push(t('today.turn_by_ai'))
    if (i.uncertain) parts.push(t('today.turn_uncertain'))
  }
  if (i.kind === 'message') {
    const words = wordsOf(i)
    if (i.detail) parts.push(t(words.to, { room: i.detail }))
    parts.push(t('today.turn_by_ai'))
    if (i.uncertain) parts.push(t('today.turn_uncertain'))
    else if (i.error) parts.push(t(words.failed))
  }
  parts.push(ago(i.at))
  return parts.filter(Boolean).join(' · ')
}

export function useOpenTurn(onDecided: () => void): { open: (i: TurnItem) => void; dialog: React.ReactNode } {
  const [asked, setAsked] = React.useState<string | null>(null)
  const done = () => (setAsked(null), onDecided())
  return {
    open: (i) => {
      if (i.kind === 'intake') return setAsked(receivedId(i))
      const to = fromTarget(i.route)
      if (to) go(to)
    },
    dialog: asked ? <ReceivedDialog id={asked} onClose={() => setAsked(null)} onDecided={done} /> : null,
  }
}

export function TurnActions({ item: i, onOpen, onDone }: { item: TurnItem; onOpen: () => void; onDone: () => void }) {
  const finish = async () => {
    if (!i.task || (await act('app.finish', { ref: i.task })) === undefined) return
    pushUndoRef(t('today.finished'), i.task)
    onDone()
  }
  if (i.kind === 'intake') return <DecideButtons id={receivedId(i)} verdict="unsure" onDecided={onDone} />
  return (
    <>
      {i.kind === 'finish' ? (
        <Button size="sm" variant="primary" onClick={() => void finish()}>
          {t('common.done')}
        </Button>
      ) : null}
      <Button size="sm" onClick={onOpen}>
        {t('common.open')}
      </Button>
      {i.kind === 'finish' ? (
        <IconButton size="sm" label={t('common.close')} onClick={() => closeTurn(turnKey(i))}>
          <X />
        </IconButton>
      ) : null}
    </>
  )
}
