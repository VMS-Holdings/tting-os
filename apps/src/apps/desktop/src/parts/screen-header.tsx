// 화면 제목 줄. 오른쪽 끝에 모든 화면 공통인 세 단추(검색 · 할 일 합치기 · 새 할 일)를 둔다.
import { Button, Kbd, PageHeader } from '@tting-os/ui'
import { Plus, Search, SquaresUnite } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { shellAction } from '../shell/actions'

/** 좁은 칸에서는 글자를 감추고 기호와 단축키만 남긴다. 거르기가 같은 줄에 있는 화면(할 일)은 더 넓어야 글자를 보인다 */
const LABELS = { wide: 'hidden @3xl/head:inline', crowded: 'hidden @6xl/head:inline' }
const ICONS = { wide: '@3xl/head:hidden', crowded: '@6xl/head:hidden' }
const KEYS = { search: '⌘K', new_task: 'N' }

export function ShellActions({ crowded }: { crowded?: boolean }) {
  const t = useT()
  const LABEL = LABELS[crowded ? 'crowded' : 'wide']
  return (
    <div data-shell-actions className="flex shrink-0 items-center gap-1.5">
      <Button variant="ghost" aria-label={t('shell.nav_search')} onClick={() => shellAction('search')} data-tour="search">
        <Search />
        <span className={LABEL}>{t('shell.nav_search')}</span>
        <Kbd>{KEYS.search}</Kbd>
      </Button>
      <Button aria-label={t('shell.merge_tasks')} onClick={() => shellAction('merge')} data-testid="merge-tasks">
        <SquaresUnite className={ICONS[crowded ? 'crowded' : 'wide']} />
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

export function ScreenHeader({ actions, ...p }: React.ComponentProps<typeof PageHeader>) {
  return (
    <PageHeader
      {...p}
      className="@container/head"
      actions={
        <>
          {actions}
          <ShellActions />
        </>
      }
    />
  )
}
