// 왼쪽 사이드바: workspace 고르기 · 검색 · 메모, 내장 플러그인 Window 묶음(b07 §4-1-1), 아래 도움말 · 문서 · 설정
import { Badge, ErrorLine, Select, SidebarItem, SidebarSection } from '@tting-os/ui'
import {
  BookOpen,
  CalendarCheck,
  CircleHelp,
  KanbanSquare,
  MessagesSquare,
  NotebookPen,
  Puzzle,
  Search,
  Settings,
  Store,
  StickyNote,
  Users,
  Waypoints,
  Zap,
} from 'lucide-react'
import * as React from 'react'
import { appVersion, fixtureMode } from '../api'
import { useLatest } from './data'
import { type MsgKey, useT } from '../i18n'
import { go, type Route, type ScreenId } from './nav'
import { NUMBER_SCREENS } from './shortcuts'
import { setWorkspace, setWorkspaces, useWorkspace, useWorkspaces } from './workspace'

const ICONS: Partial<Record<ScreenId, React.ReactNode>> = {
  today: <CalendarCheck />,
  tasks: <KanbanSquare />,
  rooms: <MessagesSquare />,
  trigger: <Zap />,
  graph: <Waypoints />,
  notes: <NotebookPen />,
  members: <Users />,
}

/** 내장 플러그인 window 의 화면 (숫자 단축키 순서) */
const WINDOW: { screen: ScreenId; label: MsgKey; key: string }[] = Object.entries(NUMBER_SCREENS).map(([key, screen]) => ({
  screen,
  label: `shell.nav_${screen}`,
  key,
}))

export function Sidebar({ route, memoCount, onSearch }: { route: Route; memoCount: number; onSearch: () => void }) {
  const t = useT()
  const is = (s: ScreenId) => route.screen === s
  return (
    <nav aria-label={t('shell.nav.label')} className="flex h-full w-nav shrink-0 flex-col border-r border-line bg-sidebar">
      {/* 창 신호등 자리 + 끌기 영역 */}
      <div className="app-drag flex h-11 shrink-0 items-end justify-end px-3 pb-1">
        {fixtureMode ? (
          <Badge tone="outline" className="no-drag">
            {t('common.fixture_mode')}
          </Badge>
        ) : null}
      </div>
      <WorkspacePicker />
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-2">
        <SidebarSection>
          <SidebarItem icon={<Search />} onClick={onSearch} shortcut="⌘K">
            {t('shell.nav_search')}
          </SidebarItem>
          <SidebarItem icon={<StickyNote />} active={is('memo')} count={memoCount} onClick={() => go({ screen: 'memo' })}>
            {t('shell.nav_memo')}
          </SidebarItem>
          <SidebarItem icon={<Store />} active={is('market')} onClick={() => go({ screen: 'market' })}>
            {t('shell.nav_market')}
          </SidebarItem>
        </SidebarSection>
        <SidebarSection title={t('shell.nav.group_window')}>
          {WINDOW.map((c) => (
            <SidebarItem key={c.screen} icon={ICONS[c.screen]} active={is(c.screen)} shortcut={c.key} onClick={() => go({ screen: c.screen })}>
              {t(c.label)}
            </SidebarItem>
          ))}
        </SidebarSection>
        <PluginMenus route={route} />
      </div>
      <div className="shrink-0 border-t border-line px-2 py-1.5">
        <SidebarItem icon={<CircleHelp />} active={is('help')} shortcut="⌘/" onClick={() => go({ screen: 'help' })}>
          {t('shell.nav_help')}
        </SidebarItem>
        <SidebarItem icon={<BookOpen />} active={is('docs')} onClick={() => go({ screen: 'docs' })}>
          {t('shell.nav_docs')}
        </SidebarItem>
        <SidebarItem icon={<Settings />} shortcut="⌘," onClick={() => go({ screen: 'settings' })}>
          {t('shell.nav.settings')}
        </SidebarItem>
        <AppVersion />
      </div>
    </nav>
  )
}

/** 레일의 플러그인 화면 + 켜진 플러그인의 메뉴 (04 §1-1, b07 §4-1) */
function PluginMenus({ route }: { route: Route }) {
  const t = useT()
  const list = useLatest('plugins.list', {}, { scopes: ['plugins'] }).data?.items ?? []
  const menus = list.filter((p) => !p.builtin && p.enabled && p.ui && p.menu)
  return (
    <SidebarSection title={t('shell.nav.group_plugins')}>
      <SidebarItem icon={<Puzzle />} active={route.screen === 'plugins'} onClick={() => go({ screen: 'plugins' })}>
        {t('shell.nav_plugins')}
      </SidebarItem>
      {menus.map((p) => (
        <SidebarItem
          key={p.id}
          icon={<Puzzle />}
          active={route.screen === 'plugin' && route.key === p.id}
          onClick={() => go({ screen: 'plugin', key: p.id })}
        >
          {p.menu?.label ?? p.name}
        </SidebarItem>
      ))}
    </SidebarSection>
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
      <ErrorLine className="px-3 pb-1" onRetry={q.reload} retryLabel={t('common.retry')}>
        {q.error}
      </ErrorLine>
    )
  if (!list.length) return null
  return (
    <div className="px-2 pb-1">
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

function AppVersion() {
  const t = useT()
  const [v, setV] = React.useState<string | null>(null)
  React.useEffect(() => {
    void appVersion().then(setV, () => setV(null))
  }, [])
  if (!v) return null
  return <div className="select-text px-2 pt-1 font-mono text-meta text-ink2">{t('shell.app_version', { version: v })}</div>
}
