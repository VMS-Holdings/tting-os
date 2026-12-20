// 대화방 머리 동작: 터미널에서 이어 가기 (복사) · 끝냄 표시 · 지우기
import { AlertDialog, IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from '@tting-task-manager/ui'
import { MoreHorizontal, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { Session } from '../../api-types'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { copyText } from '../../shell/clipboard'
import { go } from '../../shell/nav'
import { continueCommand } from './room-list'

export function RoomHeadActions({ session, deletable, onChanged }: { session: Session; deletable?: boolean; onChanged?: () => void }) {
  const t = useT()
  const [confirm, setConfirm] = React.useState(false)
  const cmd = continueCommand(session)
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
            go({ screen: session.task_ref ? 'rooms' : 'chats' })
          })
        }
      />
    </>
  )
}
