// 화면 제목 줄. 오른쪽 끝에 모든 화면 공통인 세 단추(검색 · 할 일 합치기 · 새 할 일)를 둔다.
import { Button, Kbd, PageHeader } from '@tting-os/ui'
import { Plus, Search, SquaresUnite } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { shellAction } from '../shell/actions'

/** 좁은 칸에서는 글자를 감추고 기호와 단축키만 남긴다. 같은 줄에 단추가 더 있는 화면(Explorer)과 거르기가 있는 화면(할 일)은 더 넓어야 글자를 보인다 */
export type HeadRoom = 'wide' | 'busy' | 'crowded'
export const HEAD_LABEL: Record<HeadRoom, string> = { wide: 'hidden @3xl/head:inline', busy: 'hidden @5xl/head:inline', crowded: 'hidden @6xl/head:inline' }
const ICONS: Record<HeadRoom, string> = { wide: '@3xl/head:hidden', busy: '@5xl/head:hidden', crowded: '@6xl/head:hidden' }
const KEYS = { search: '⌘K', new_task: 'N' }

export function ShellActions({ crowded, room = crowded ? 'crowded' : 'wide' }: { crowded?: boolean; room?: HeadRoom }) {
  const t = useT()
  const LABEL = HEAD_LABEL[room]
  return (
    <div data-shell-actions className="flex shrink-0 items-center gap-1.5">
      <Button variant="ghost" aria-label={t('shell.nav_search')} onClick={() => shellAction('search')} data-tour="search">
        <Search />
        <span className={LABEL}>{t('shell.nav_search')}</span>
        <Kbd>{KEYS.search}</Kbd>
      </Button>
      <Button aria-label={t('shell.merge_tasks')} onClick={() => shellAction('merge')} data-testid="merge-tasks">
        <SquaresUnite className={ICONS[room]} />
        <span className={LABEL}>{t('shell.merge_tasks')}</span>
      </Button>
      <Button variant="primary" aria-label={t('shell.new_task')} onClick={() => shellAction('new_task')} data-testid="new-task">
        <Plus />
        <span className={LABEL}>{t('shell.new_task')}</span>
        <Kbd className="border-transparent bg-transparent text-bg">{KEYS.new_task}</Kbd>
      </Button>
    </div>
  )
}

export function ScreenHeader({ actions, room, ...p }: React.ComponentProps<typeof PageHeader> & { room?: HeadRoom }) {
  return (
    <PageHeader
      {...p}
      className="@container/head"
      actions={
        <>
          {actions}
          <ShellActions room={room} />
        </>
      }
    />
  )
}
