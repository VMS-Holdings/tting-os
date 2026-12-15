// Window 모드 사이드바: 내장 플러그인 window 의 화면 · Marketplace · 플러그인, 아래 도움말 · 문서 · 버전
import { SidebarItem, SidebarSection } from '@tting-os/ui'
import { BookOpen, CircleHelp, ListChecks, Mail, NotebookPen, Puzzle, Store, Users, Waypoints, Zap } from 'lucide-react'
import * as React from 'react'
import { appVersion } from '../api'
import { useLatest } from './data'
import { useT } from '../i18n'
import { go, type Route, type ScreenId } from './nav'
import { WINDOW_SCREENS } from './views'

const ICONS: Record<(typeof WINDOW_SCREENS)[number], React.ReactNode> = {
  note: <NotebookPen />,
  tasks: <ListChecks />,
  mail: <Mail />,
  people: <Users />,
  graph: <Waypoints />,
  trigger: <Zap />,
  market: <Store />,
}

export function Sidebar({ route, counts }: { route: Route; counts: Partial<Record<ScreenId, number>> }) {
  const t = useT()
  const is = (s: ScreenId) => route.screen === s
  return (
    <nav aria-label={t('shell.nav.label')} data-tour="window-nav" className="flex h-full w-nav shrink-0 flex-col border-r border-line bg-sidebar">
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-2 pt-2">
        <SidebarSection title={t('shell.nav.group_window')}>
          {WINDOW_SCREENS.map((s) => (
            <SidebarItem key={s} icon={ICONS[s]} active={is(s)} count={counts[s]} onClick={() => go({ screen: s })}>
              {t(`shell.nav_${s}`)}
            </SidebarItem>
          ))}
        </SidebarSection>
        <PluginMenus route={route} />
      </div>
      <div className="shrink-0 border-t border-line px-2 py-1.5">
        <div data-tour="help">
          <SidebarItem icon={<CircleHelp />} active={is('help')} shortcut="⌘/" onClick={() => go({ screen: 'help' })}>
            {t('shell.nav_help')}
          </SidebarItem>
        </div>
        <SidebarItem icon={<BookOpen />} active={is('docs')} onClick={() => go({ screen: 'docs' })}>
          {t('shell.nav_docs')}
        </SidebarItem>
        <AppVersion />
      </div>
    </nav>
  )
}

/** 레일의 플러그인 화면 + 켜진 플러그인의 메뉴 */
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

function AppVersion() {
  const t = useT()
  const [v, setV] = React.useState<string | null>(null)
  React.useEffect(() => {
    void appVersion().then(setV, () => setV(null))
  }, [])
  if (!v) return null
  return <div className="select-text px-2 pt-1 font-mono text-meta text-ink2">{t('shell.app_version', { version: v })}</div>
}
