// 화면 한 장의 틀(@tting-task-manager/ui `ScreenFrame`)에 보기 전환을 넣은 것. 할 일을 보는 화면은 `TaskScreen`, 나머지는 `Screen` 으로만 틀을 잡는다.
import { Button, Kbd, ScreenFrame, Skeleton, SkeletonList } from '@tting-task-manager/ui'
import { Search, SquaresUnite } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { shellAction } from '../shell/actions'
import { keyText } from '../shell/hotkey'
import { ViewSwitch } from './slot-views'

/** 제목 줄이 944px 보다 좁으면 단추는 글자를 감추고 기호와 단축키만 남긴다. 모든 화면이 같은 폭에서 바뀌어 단추 자리가 같다 */
export const HEAD_LABEL = 'hidden @5xl/head:inline'
const HEAD_ICON = '@5xl/head:hidden'
/** 탭과 단추가 한 줄에 많은 화면의 단추 글자는 더 넓어야(1168px) 보이고, 그래도 탭이 잘리면 감춘다 */
export const HEAD_LABEL_BUSY = 'hidden @7xl/head:inline group-data-[tight]/head:hidden'
const SEARCH_KEY = keyText('⌘K')

/** 할 일을 보는 화면의 공통 단추: 검색 · 할 일 합치기. 새 할 일은 늘 떠 있는 입력이 맡는다 */
function TaskActions() {
  const t = useT()
  return (
    <div data-shell-actions className="flex shrink-0 items-center gap-1.5">
      <Button variant="ghost" aria-label={t('shell.nav_search')} onClick={() => shellAction('search')} data-tour="search">
        <Search />
        <span className={HEAD_LABEL}>{t('shell.nav_search')}</span>
        <Kbd>{SEARCH_KEY}</Kbd>
      </Button>
      <Button aria-label={t('shell.merge_tasks')} onClick={() => shellAction('merge')} data-testid="merge-tasks">
        <SquaresUnite className={HEAD_ICON} />
        <span className={HEAD_LABEL}>{t('shell.merge_tasks')}</span>
      </Button>
    </div>
  )
}

/** 제목 줄에 그 화면의 단추만 있는 화면 */
export function Screen({ actions, ...p }: React.ComponentProps<typeof ScreenFrame>) {
  return (
    <ScreenFrame
      {...p}
      actions={
        <>
          <ViewSwitch />
          {actions}
        </>
      }
    />
  )
}

/** 화면을 불러오는 동안의 틀: 제목 줄 자리와 목록 자리표. 셸(보기 칸이 뜨기 전)과 칸(화면 코드를 받는 동안)이 같은 것을 그려 끊기지 않는다 */
export function ScreenLoading() {
  const t = useT()
  return (
    <ScreenFrame title={t('common.loading')} hideTitle lead={<Skeleton className="h-6 w-32" />} aria-busy data-screen-loading>
      <SkeletonList className="px-screen-x py-4" rows={6} />
    </ScreenFrame>
  )
}

/** 할 일을 보는 화면(오늘 · 할 일 · 대화 · Explorer): 그 화면의 단추 뒤에 공통 단추가 붙는다 */
export function TaskScreen(p: Omit<React.ComponentProps<typeof ScreenFrame>, 'common'>) {
  return <Screen {...p} common={<TaskActions />} />
}
