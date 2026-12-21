// 대화방 머리 동작: 터미널에서 이어 가기 (복사) · 주제로 옮기기 · 끝냄 표시 · 지우기
import { AlertDialog, IconButton, Menu, MenuContent, MenuItem, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuSub, MenuSubContent, MenuSubTrigger, MenuTrigger } from '@tting-task-manager/ui'
import { MoreHorizontal, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { Session, Topic } from '../../api-types'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { copyText } from '../../shell/clipboard'
import { go } from '../../shell/nav'
import { continueCommand } from './room-list'

const NONE = '-'
const NEW = '+'

export function RoomHeadActions({ session, topics, deletable, onChanged, onDeleted }: { session: Session; /** 옮길 수 있는 주제 (일반 대화) */ topics?: Topic[]; deletable?: boolean; onChanged?: () => void; /** 지운 뒤 할 일. 없으면 목록으로 간다 */ onDeleted?: () => void }) {
  const t = useT()
  const [confirm, setConfirm] = React.useState(false)
  const cmd = continueCommand(session)
  const move = async (to: string) => {
    const id = to === NEW ? (await act('chat.save_topic', { title: session.title ?? t('chat.untitled') }))?.id : to === NONE ? null : to
    if (id !== undefined && (await act('chat.set_topic', { session: session.id, topic: id }))) onChanged?.()
  }
  const copy = () => cmd && void copyText(cmd, { label: t('chat.continue_copied'), description: cmd })
  return (
    <>
      {cmd ? (
        <IconButton size="sm" label={t('chat.continue_terminal')} onClick={copy} data-testid="continue-terminal">
          <SquareTerminal />
        </IconButton>
      ) : null}
      <Menu>
        <MenuTrigger asChild>
          <IconButton size="sm" label={t('common.menu')} noTooltip>
            <MoreHorizontal />
          </IconButton>
        </MenuTrigger>
        <MenuContent>
          {cmd ? <MenuItem onSelect={copy}>{t('chat.continue_terminal')}</MenuItem> : null}
          {topics ? (
            <MenuSub>
              <MenuSubTrigger>{t('chat.topic_move')}</MenuSubTrigger>
              <MenuSubContent className="max-w-pane-lg">
                <MenuRadioGroup value={session.topic_id ?? NONE} onValueChange={(v) => void move(v)}>
                  {topics.map((x) => (
                    <MenuRadioItem key={x.id} value={x.id}>
                      <span className="truncate">{x.title}</span>
                    </MenuRadioItem>
                  ))}
                  <MenuRadioItem value={NONE}>{t('chat.no_topic')}</MenuRadioItem>
                </MenuRadioGroup>
                <MenuSeparator />
                <MenuItem onSelect={() => void move(NEW)}>{t('chat.new_topic')}</MenuItem>
              </MenuSubContent>
            </MenuSub>
          ) : null}
          <MenuItem onSelect={() => void act('chat.set_done', { session: session.id, done: !session.done_at }).then((r) => r !== undefined && onChanged?.())}>
            {session.done_at ? t('chat.reopen_room') : t('chat.finish_room')}
          </MenuItem>
          {deletable ? (
            <>
              <MenuSeparator />
              <MenuItem danger onSelect={() => setConfirm(true)}>
                {t('common.delete')}
              </MenuItem>
            </>
          ) : null}
        </MenuContent>
      </Menu>
      <AlertDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={t('chat.delete_room')}
        description={session.title ?? session.id}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() =>
          void act('chat.delete', { session: session.id }).then((r) => {
            if (r === undefined) return
            onChanged?.()
            if (onDeleted) onDeleted()
            else go({ screen: session.task_ref ? 'rooms' : 'chats' })
          })
        }
      />
    </>
  )
}
