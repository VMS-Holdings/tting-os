// 맨 위 막대: macOS 창 버튼 자리 · 네 보기(Today · Tasks · Chatting · Window) · workspace · 검색 · 설정
import { Badge, Button, ErrorLine, IconButton, Kbd, Segmented, Select } from '@tting-os/ui'
import { Search, Settings } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../api'
import { useT } from '../i18n'
import { useLatest } from './data'
import { go, type Route } from './nav'
import { goView, VIEWS, viewOf } from './views'
import { setWorkspace, setWorkspaces, useWorkspace, useWorkspaces } from './workspace'

const SEARCH_KEY = '⌘K'

export function TopBar({ route, onSearch }: { route: Route; onSearch: () => void }) {
  const t = useT()
  return (
    <header className="app-drag flex h-11 shrink-0 items-center gap-2 border-b border-line bg-sidebar ps-20 pe-2">
      <div data-tour="views" className="no-drag shrink-0">
        <Segmented
          aria-label={t('shell.view.label')}
          value={viewOf(route.screen)}
          onChange={goView}
          options={VIEWS.map((v) => ({ value: v.id, label: t(v.label) }))}
        />
      </div>
      {fixtureMode ? (
        <Badge tone="outline" className="no-drag">
          {t('common.fixture_mode')}
        </Badge>
      ) : null}
      <div className="flex-1" />
      <WorkspacePicker />
      <Button size="sm" variant="ghost" className="no-drag shrink-0" onClick={onSearch} data-tour="search">
        <Search />
        {t('shell.nav_search')}
        <Kbd>{SEARCH_KEY}</Kbd>
      </Button>
      <IconButton label={t('shell.nav_settings')} className="no-drag" onClick={() => go({ screen: 'settings' })} data-tour="settings">
        <Settings />
      </IconButton>
    </header>
  )
}

/** 할 일은 workspace 마다 있다. 하나뿐이면 이름만 보인다 */
function WorkspacePicker() {
  const t = useT()
  const q = useLatest('workspaces.list', {})
  React.useEffect(() => {
    if (q.data) setWorkspaces(q.data.items)
  }, [q.data])
  const list = useWorkspaces()
  const current = useWorkspace()
  if (q.error && !list.length)
    return (
      <ErrorLine className="no-drag" onRetry={q.reload} retryLabel={t('common.retry')}>
        {q.error}
      </ErrorLine>
    )
  if (!list.length) return null
  return (
    <div className="no-drag w-field-sm shrink-0">
      <Select
        size="sm"
        aria-label={t('shell.workspace')}
        value={current ?? undefined}
        onValueChange={setWorkspace}
        disabled={list.length < 2}
        options={list.map((w) => ({ value: w.name, label: w.name }))}
      />
    </div>
  )
}
