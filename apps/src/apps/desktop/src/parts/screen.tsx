// 화면 한 장의 틀(@tting-os/ui `ScreenFrame`)에 공통 단추(검색 · 할 일 합치기 · 새 할 일)와 보기 전환을 넣은 것. 화면은 이것으로만 틀을 잡는다.
import { Button, Kbd, ScreenFrame } from '@tting-os/ui'
import { Plus, Search, SquaresUnite } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { shellAction } from '../shell/actions'
import { ViewSwitch } from './slot-views'

/** 제목 줄이 944px 보다 좁으면 단추는 글자를 감추고 기호와 단축키만 남긴다. 모든 화면이 같은 폭에서 바뀌어 단추 자리가 같다 */
export const HEAD_LABEL = 'hidden @5xl/head:inline'
const HEAD_ICON = '@5xl/head:hidden'
/** 탭과 단추가 한 줄에 많은 화면의 단추 글자는 더 넓어야(1168px) 보이고, 그래도 탭이 잘리면 감춘다 */
export const HEAD_LABEL_BUSY = 'hidden @7xl/head:inline group-data-[tight]/head:hidden'
const KEYS = { search: '⌘K', new_task: 'N' }

/**
 * 제목 줄 오른쪽의 공통 단추.
 * `float`: 입력이 늘 떠 있는 화면(오늘 · 할 일 · 대화 · Explorer) — 검색 · 할 일 합치기
 * `new`: 할 일을 만들 거리가 있는 화면(노트 · 메일 · 사람 …) — 검색 · 할 일 합치기 · 새 할 일
 * `search`: 할 일과 상관없는 화면(설정 · 도움말 · 플러그인 …) — 검색
 */
export type HeadKind = 'float' | 'new' | 'search'

function ShellActions({ kind }: { kind: HeadKind }) {
  const t = useT()
  return (
    <div data-shell-actions className="flex shrink-0 items-center gap-1.5">
      <Button variant="ghost" aria-label={t('shell.nav_search')} onClick={() => shellAction('search')} data-tour="search">
        <Search />
        <span className={HEAD_LABEL}>{t('shell.nav_search')}</span>
        <Kbd>{KEYS.search}</Kbd>
      </Button>
      {kind === 'search' ? null : (
        <Button aria-label={t('shell.merge_tasks')} onClick={() => shellAction('merge')} data-testid="merge-tasks">
          <SquaresUnite className={HEAD_ICON} />
          <span className={HEAD_LABEL}>{t('shell.merge_tasks')}</span>
        </Button>
      )}
      {kind === 'new' ? (
        <Button variant="primary" aria-label={t('shell.new_task')} onClick={() => shellAction('new_task')} data-testid="new-task">
          <Plus />
          <span className={HEAD_LABEL}>{t('shell.new_task')}</span>
          <Kbd className="border-transparent bg-transparent text-bg">{KEYS.new_task}</Kbd>
        </Button>
      ) : null}
    </div>
  )
}

export function Screen({ head, actions, ...p }: Omit<React.ComponentProps<typeof ScreenFrame>, 'common'> & { head: HeadKind }) {
  return (
    <ScreenFrame
      {...p}
      actions={
        <>
          <ViewSwitch />
          {actions}
        </>
      }
      common={<ShellActions kind={head} />}
    />
  )
}
