// heading: 뒤로 · 앞으로, 탭 넷, 끌기 영역. 오른쪽은 앱 전체에 걸친 것(진행 중인 작업 · AI 사용량 · 알림) 자리다.
import { Badge, IconButton, Segmented } from '@tting-os/ui'
import { ChevronLeft, ChevronRight } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../api'
import { useT } from '../i18n'
import { back, forward, type Route, useCanMove } from './nav'
import { goView, type ViewId, VIEWS, viewOf } from './views'

export function Heading({ route, children }: { route: Route; children?: React.ReactNode }) {
  const t = useT()
  const can = useCanMove()
  return (
    <header className="app-drag flex h-heading shrink-0 items-center gap-1 border-b border-line bg-bg pr-3 pl-2">
      <IconButton label={t('common.action.back')} className="no-drag" disabled={!can.back} onClick={back} data-testid="nav-back">
        <ChevronLeft />
      </IconButton>
      <IconButton label={t('shell.forward')} className="no-drag" disabled={!can.forward} onClick={forward} data-testid="nav-forward">
        <ChevronRight />
      </IconButton>
      <div data-tour="views" className="no-drag ml-2 shrink-0">
        <Segmented<ViewId | ''>
          aria-label={t('shell.view.label')}
          value={viewOf(route.screen) ?? ''}
          onChange={(v) => v && goView(v, route.screen)}
          options={VIEWS.map((v) => ({ value: v.id, label: t(v.label) }))}
        />
      </div>
      {fixtureMode ? (
        <Badge tone="outline" className="no-drag ml-2">
          {t('common.fixture_mode')}
        </Badge>
      ) : null}
      <div className="flex-1" />
      <div data-tour="heading-status" className="flex shrink-0 items-center gap-1">
        {children}
      </div>
    </header>
  )
}
