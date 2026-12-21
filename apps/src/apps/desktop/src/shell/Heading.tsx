// heading: 뒤로 · 앞으로, 그 화면의 탭(할 일에서만 할 일 · 대화 · Explorer), 끌기 영역. 오른쪽은 앱 전체에 걸친 것(진행 중인 작업 · AI 사용량 · 알림 · 업데이트) 자리다.
import { Badge, cn, IconButton, Segmented } from '@tting-task-manager/ui'
import { ChevronLeft, ChevronRight } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../api'
import { useT } from '../i18n'
import { back, forward, type Route, useCanMove } from './nav'
import { goView, type ViewId, viewOf, viewsOn } from './views'

/** `clear`: 사이드바가 좁아 창 단추가 heading 위로 넘어온다 (macOS). 그만큼 비운다 */
export function Heading({ route, clear, children }: { route: Route; clear?: boolean; children?: React.ReactNode }) {
  const t = useT()
  const can = useCanMove()
  const tabs = React.useRef<HTMLDivElement>(null)
  const view = viewOf(route.screen)
  const views = viewsOn(route.screen)
  // 누른 탭에 초점 테두리가 남아 다른 탭에서도 골라진 것처럼 보이지 않게 한다
  React.useEffect(() => {
    const el = document.activeElement
    if (el instanceof HTMLElement && tabs.current?.contains(el) && el.getAttribute('aria-checked') !== 'true') el.blur()
  }, [view, route.screen])
  return (
    <header data-tauri-drag-region className={cn('app-drag flex h-heading shrink-0 items-center gap-1 border-b border-line bg-bg pr-3', clear ? 'pl-7' : 'pl-2')}>
      <IconButton label={t('common.action.back')} className="no-drag" disabled={!can.back} onClick={back} data-testid="nav-back">
        <ChevronLeft />
      </IconButton>
      <IconButton label={t('shell.forward')} className="no-drag" disabled={!can.forward} onClick={forward} data-testid="nav-forward">
        <ChevronRight />
      </IconButton>
      {views.length ? (
        <div ref={tabs} data-tour="views" className="no-drag no-scrollbar ml-2 min-w-0 overflow-x-auto">
          <Segmented<ViewId | ''>
            aria-label={t('shell.view.label')}
            value={view ?? ''}
            onChange={(v) => v && goView(v, route.screen)}
            options={views.map((v) => ({ value: v.id, label: t(v.label) }))}
          />
        </div>
      ) : null}
      {fixtureMode ? (
        <Badge tone="outline" className="no-drag ml-2 shrink-0 max-narrow:hidden">
          {t('common.fixture_mode')}
        </Badge>
      ) : null}
      <div data-tauri-drag-region className="flex-1" />
      <div data-tour="heading-status" className="flex shrink-0 items-center gap-1">
        {children}
      </div>
    </header>
  )
}
