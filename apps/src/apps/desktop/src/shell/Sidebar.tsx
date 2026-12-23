// side navigation: 창 전체 높이. 맨 위 창 단추 자리(macOS) → 오늘 → Explorer 묶음 → Extensions 묶음 → workspace · 도움말 · 설정 → 맨 아래 AI 비서 · 내 프로필.
import { cn, ErrorLine, IconButton, Menu, MenuContent, MenuItem, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuTrigger, SidebarItem, SidebarRail, SidebarSection, Tooltip } from '@tting-task-manager/ui'
import { ChevronsUpDown, CircleHelp, ListChecks, Mail, MessageSquare, NotebookPen, PanelLeft, Plus, Puzzle, Settings, Sun, Users, Waypoints, Zap } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import type { SideLive } from '../parts/live'
import { useSettings } from '../screens/settings/useSettings'
import { shellAction } from './actions'
import { assistantName } from './Assistant'
import { AssistantLook } from './AssistantLook'
import { useLatest } from './data'
import { keyText } from './hotkey'
import { go, type Route, type ScreenId } from './nav'
import { setRail, useRail } from './rail'
import { EXPLORER_HOME, SIDE_EXPLORER, SIDE_EXTENSIONS, sideRoute } from './views'
import { setWorkspace, setWorkspaces, useWorkspace, useWorkspaces } from './workspace'

type Item = 'today' | (typeof SIDE_EXPLORER)[number] | (typeof SIDE_EXTENSIONS)[number]

const ICONS: Record<Item, React.ReactNode> = {
  today: <Sun />,
  tasks: <ListChecks />,
  chats: <MessageSquare />,
  note: <NotebookPen />,
  mail: <Mail />,
  people: <Users />,
  trigger: <Zap />,
  graph: <Waypoints />,
  plugins: <Puzzle />,
}

/** 할 일 항목은 세 보기에서, 플러그인 항목은 플러그인 목록과 Marketplace 에서 켜진다 */
const SAME_ITEM: Partial<Record<ScreenId, ScreenId>> = { rooms: 'tasks', explorer: 'tasks', market: 'plugins' }

/** side navigation 의 틀. 앱 메뉴와, 설정이 열려 있는 동안 그 자리를 대신하는 설정 메뉴가 같이 쓴다 */
export function NavFrame({ label, windowButtons, rail, corner, children, ...p }: React.ComponentProps<'nav'> & { label: string; windowButtons: boolean; rail?: boolean; /** 창 단추 옆자리 */ corner?: React.ReactNode }) {
  return (
    <nav aria-label={label} data-rail={rail || undefined} className={cn('flex h-full shrink-0 flex-col border-r border-line bg-sidebar', rail ? 'w-nav-rail' : 'w-nav')} {...p}>
      <div data-tauri-drag-region data-window-buttons={windowButtons || undefined} className={cn('app-drag flex shrink-0 items-center justify-end px-2', windowButtons || corner ? 'h-heading' : 'h-2')}>
        {corner}
      </div>
      {children}
    </nav>
  )
}

interface SidebarProps {
  route: Route
  counts: Partial<Record<ScreenId, number>>
  /** 「할 일」 · 「일반 대화」에 붙는 안 끝난 것 (목록에서 표시가 붙은 줄) */
  live: { tasks: SideLive; chats: SideLive }
  windowButtons: boolean
  /** 설정이 열려 있다. 내리지 않고 가려 workspace 목록 · 플러그인 메뉴 · 스크롤이 남는다 */
  hidden: boolean
}

export function Sidebar({ route, counts, live, windowButtons, hidden }: SidebarProps) {
  const t = useT()
  const rail = useRail()
  const at = SAME_ITEM[route.screen] ?? route.screen
  const toggle = (
    <IconButton size="md" className="no-drag" label={t(rail ? 'shell.nav_unfold' : 'shell.nav_fold')} aria-expanded={!rail} onClick={() => setRail(!rail)} data-testid="nav-rail">
      <PanelLeft />
    </IconButton>
  )
  const item = (s: Item) => {
    const name = t(`shell.nav_${s}`)
    const l = live[s as keyof typeof live] as SideLive | undefined
    if (!l?.n)
      return (
        <SidebarItem key={s} icon={ICONS[s]} active={at === s} count={counts[s]} onClick={() => go(sideRoute(s))} data-testid={`nav-${s}`}>
          {name}
        </SidebarItem>
      )
    return (
      <SidebarItem
        key={s}
        icon={ICONS[s]}
        active={at === s}
        count={l.n}
        quiet={!l.mine}
        busy={l.working ? t('tasks.live_working') : undefined}
        aria-label={t(l.working ? 'shell.nav_unfinished_working' : 'shell.nav_unfinished', { name, n: l.n })}
        onClick={() => go(sideRoute(s))}
        data-testid={`nav-${s}`}
      >
        {name}
      </SidebarItem>
    )
  }
  return (
    <SidebarRail.Provider value={rail}>
    <NavFrame label={t('shell.nav.label')} windowButtons={windowButtons} rail={rail} corner={rail ? undefined : toggle} hidden={hidden} data-tour="side-nav">
      {rail ? <div className="flex shrink-0 justify-center py-1.5">{toggle}</div> : null}
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-2">
        <SidebarSection>{item('today')}</SidebarSection>
        <SidebarSection
          title={
            <button
              type="button"
              data-testid="nav-explorer"
              onClick={() => go(EXPLORER_HOME)}
              className="no-drag -mx-1 cursor-default rounded-sm px-1 hover:text-ink"
            >
              {t('shell.view_explorer')}
            </button>
          }
        >
          {SIDE_EXPLORER.map(item)}
        </SidebarSection>
        <SidebarSection title={<span data-testid="nav-extensions">{t('shell.nav_extensions')}</span>}>
          {SIDE_EXTENSIONS.map(item)}
          <PluginMenus route={route} />
        </SidebarSection>
      </div>
      <div className="shrink-0 border-t border-line px-2 py-1.5">
        <WorkspacePicker rail={rail} />
        <div data-tour="help" className="flex flex-col">
          <SidebarItem icon={<CircleHelp />} active={at === 'help'} shortcut={keyText('⌘/')} onClick={() => go({ screen: 'help' })}>
            {t('shell.nav_help')}
          </SidebarItem>
        </div>
        <div data-tour="settings" className="flex flex-col">
          <SidebarItem icon={<Settings />} shortcut={keyText('⌘,')} onClick={() => go({ screen: 'settings' })}>
            {t('shell.nav_settings')}
          </SidebarItem>
        </div>
      </div>
      <div className="shrink-0 border-t border-line px-2 py-1.5">
        <AssistantItem rail={rail} />
        <ProfileItem rail={rail} />
      </div>
    </NavFrame>
    </SidebarRail.Provider>
  )
}

const ME_ROW = 'no-drag flex h-8 w-full cursor-default items-center gap-2.5 rounded-md px-2.5 text-left text-sub font-medium text-ink hover:bg-hover'
const RAIL_ROW = 'no-drag mx-auto flex size-8 cursor-default items-center justify-center rounded-md hover:bg-hover'

/** 접었을 때는 기호만 남고 이름은 툴팁으로 보인다 */
const Named = ({ rail, name, children }: { rail: boolean; name: string; children: React.ReactElement }) =>
  rail ? (
    <Tooltip content={name} side="right">
      {children}
    </Tooltip>
  ) : (
    children
  )

/** AI 비서. 누르면 비서 설정을 연다 (부르기는 Ctrl 두 번) */
function AssistantItem({ rail }: { rail: boolean }) {
  const t = useT()
  const { data } = useSettings()
  const name = assistantName(data)
  return (
    <Named rail={rail} name={name}>
      <button type="button" data-testid="nav-assistant" aria-label={t('assistant.row', { name })} className={rail ? RAIL_ROW : ME_ROW} onClick={() => go({ screen: 'settings', tab: 'assistant' })}>
        <span className="inline-flex size-5 shrink-0">
          <AssistantLook round className="size-5" />
        </span>
        {rail ? null : (
          <>
            <span className="min-w-0 flex-1 truncate">{name}</span>
            <span className="text-min font-normal text-ink2">{t('assistant.label')}</span>
          </>
        )}
      </button>
    </Named>
  )
}

function ProfileItem({ rail }: { rail: boolean }) {
  const t = useT()
  const me = useLatest('app.people', {}, { scopes: ['people', 'settings'] }).data?.people.find((p) => p.me)
  const tting = useLatest('tting.status', {}, { scopes: ['tting', 'accounts'] }).data
  const name = me?.name || tting?.identity || t('assistant.profile')
  return (
    <Named rail={rail} name={name}>
      <button type="button" data-testid="nav-profile" aria-label={t('assistant.profile_open', { name })} className={rail ? RAIL_ROW : ME_ROW} onClick={() => go({ screen: 'settings', tab: 'account' })}>
        <span aria-hidden className="inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-ink text-min font-semibold text-bg">
          {name.slice(0, 1).toUpperCase()}
        </span>
        {rail ? null : <span className="min-w-0 flex-1 truncate">{name}</span>}
      </button>
    </Named>
  )
}

/** 켜진 플러그인 중 메뉴가 있는 것 */
function PluginMenus({ route }: { route: Route }) {
  const list = useLatest('plugins.list', {}, { scopes: ['plugins'] }).data?.items ?? []
  return list
    .filter((p) => p.enabled && p.ui && p.menu)
    .map((p) => (
      <SidebarItem key={p.id} icon={<Puzzle />} active={route.screen === 'plugin' && route.key === p.id} onClick={() => go({ screen: 'plugin', key: p.id })}>
        {p.menu?.label ?? p.name}
      </SidebarItem>
    ))
}

/** workspace 가 둘 이상일 때만 보인다. 바꾸면 오늘 · 할 일 · 대화가 같이 바뀐다 */
function WorkspacePicker({ rail }: { rail: boolean }) {
  const t = useT()
  const q = useLatest('workspaces.list', {}, { scopes: ['settings', 'projects'] })
  React.useEffect(() => {
    if (q.data) setWorkspaces(q.data.items)
  }, [q.data])
  const list = useWorkspaces()
  const current = useWorkspace()
  if (q.error && !list.length)
    return (
      <ErrorLine className="px-2.5 py-1" onRetry={q.reload} retryLabel={t('common.retry')}>
        {q.error}
      </ErrorLine>
    )
  if (list.length < 2) return null
  const name = current ?? list[0]!.name
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          data-testid="workspace-picker"
          aria-label={t('shell.workspace_pick', { name })}
          title={rail ? name : undefined}
          className={rail ? RAIL_ROW : ME_ROW}
        >
          <span aria-hidden className="inline-flex size-5 shrink-0 items-center justify-center rounded-sm bg-ink text-min font-semibold text-bg">
            {name.slice(0, 1).toUpperCase()}
          </span>
          {rail ? null : (
            <>
              <span className="min-w-0 flex-1 truncate">{name}</span>
              <ChevronsUpDown aria-hidden className="size-3.5 shrink-0 text-ink2" />
            </>
          )}
        </button>
      </MenuTrigger>
      <MenuContent align="start" side="top" className="w-field-sm">
        <MenuRadioGroup value={name} onValueChange={setWorkspace}>
          {list.map((w) => (
            <MenuRadioItem key={w.name} value={w.name}>
              {w.name}
            </MenuRadioItem>
          ))}
        </MenuRadioGroup>
        <MenuSeparator />
        <MenuItem onSelect={() => shellAction('new_workspace')}>
          <Plus />
          {t('settings.workspace.new')}
        </MenuItem>
        <MenuItem onSelect={() => go({ screen: 'settings', tab: 'workspace' })}>
          <Settings />
          {t('explorer.menu_rename')}
        </MenuItem>
      </MenuContent>
    </Menu>
  )
}
