// side navigation: 창 전체 높이. 맨 위 창 단추 자리(macOS) → 오늘 → Explorer 묶음 → Extensions 묶음 → workspace · 도움말 · 설정 → 맨 아래 AI 비서 · 내 프로필.
import { cn, ErrorLine, Menu, MenuContent, MenuItem, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuTrigger, SidebarItem, SidebarSection } from '@tting-os/ui'
import { ChevronsUpDown, CircleHelp, ListChecks, Mail, MessageSquare, NotebookPen, Plus, Puzzle, Settings, Sun, Users, Waypoints, Zap } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { useSettings } from '../screens/settings/useSettings'
import { shellAction } from './actions'
import { assistantName } from './Assistant'
import { getHoldTimes, useAssistantMode, useHeldMs } from './assistant-state'
import { AssistantLook } from './AssistantLook'
import { useLatest } from './data'
import { phaseAt, ringAt } from './hold'
import { go, type Route, type ScreenId } from './nav'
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
export function NavFrame({ label, windowButtons, children, ...p }: React.ComponentProps<'nav'> & { label: string; windowButtons: boolean }) {
  return (
    <nav aria-label={label} className="flex h-full w-nav shrink-0 flex-col border-r border-line bg-sidebar" {...p}>
      <div data-tauri-drag-region data-window-buttons={windowButtons || undefined} className={cn('app-drag shrink-0', windowButtons ? 'h-heading' : 'h-2')} />
      {children}
    </nav>
  )
}

interface SidebarProps {
  route: Route
  counts: Partial<Record<ScreenId, number>>
  windowButtons: boolean
  /** 설정이 열려 있다. 내리지 않고 가려 workspace 목록 · 플러그인 메뉴 · 스크롤이 남는다 */
  hidden: boolean
}

export function Sidebar({ route, counts, windowButtons, hidden }: SidebarProps) {
  const t = useT()
  const at = SAME_ITEM[route.screen] ?? route.screen
  const item = (s: Item) => (
    <SidebarItem key={s} icon={ICONS[s]} active={at === s} count={counts[s]} onClick={() => go(sideRoute(s))} data-testid={`nav-${s}`}>
      {t(`shell.nav_${s}`)}
    </SidebarItem>
  )
  return (
    <NavFrame label={t('shell.nav.label')} windowButtons={windowButtons} hidden={hidden} data-tour="side-nav">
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
        <WorkspacePicker />
        <div data-tour="help">
          <SidebarItem icon={<CircleHelp />} active={at === 'help'} shortcut="⌘/" onClick={() => go({ screen: 'help' })}>
            {t('shell.nav_help')}
          </SidebarItem>
        </div>
        <div data-tour="settings">
          <SidebarItem icon={<Settings />} shortcut="⌘," onClick={() => go({ screen: 'settings' })}>
            {t('shell.nav_settings')}
          </SidebarItem>
        </div>
      </div>
      <div className="shrink-0 border-t border-line px-2 py-1.5">
        <AssistantItem />
        <ProfileItem />
      </div>
    </NavFrame>
  )
}

const ME_ROW = 'no-drag flex h-8 w-full cursor-default items-center gap-2.5 rounded-md px-2.5 text-left text-sub font-medium text-ink hover:bg-hover'
const RING = 2 * Math.PI * 12

/** AI 비서. ⌘ · Ctrl 을 누르고 있으면 아이콘이 떨리고 고리가 찬다. 다 차면 비서가 content 쪽으로 나온다 */
function AssistantItem() {
  const t = useT()
  const { data } = useSettings()
  const heldMs = useHeldMs()
  const warm = useAssistantMode() === 'idle' && phaseAt(heldMs, getHoldTimes()) === 'warm'
  const name = assistantName(data)
  return (
    <button type="button" data-testid="nav-assistant" data-warm={warm || undefined} aria-label={t('assistant.row', { name })} className={ME_ROW} onClick={() => go({ screen: 'settings', tab: 'assistant' })}>
      <span className="relative inline-flex size-5 shrink-0 items-center justify-center">
        <span className={cn('inline-flex size-5', warm && 'animate-shake motion-reduce:animate-none')}>
          <AssistantLook round className="size-5" />
        </span>
        {warm ? (
          <svg viewBox="0 0 28 28" aria-hidden data-testid="nav-assistant-ring" className="absolute -inset-1 size-7 -rotate-90">
            <circle cx="14" cy="14" r="12" className="fill-none stroke-input" strokeWidth="2.5" />
            <circle cx="14" cy="14" r="12" className="fill-none stroke-accent" strokeWidth="2.5" strokeLinecap="round" strokeDasharray={RING} strokeDashoffset={RING * (1 - ringAt(heldMs, getHoldTimes().showMs))} />
          </svg>
        ) : null}
      </span>
      <span className="min-w-0 flex-1 truncate">{name}</span>
      <span className="text-min font-normal text-ink2">{t('assistant.label')}</span>
    </button>
  )
}

function ProfileItem() {
  const t = useT()
  const me = useLatest('app.people', {}, { scopes: ['people', 'settings'] }).data?.people.find((p) => p.me)
  const tting = useLatest('tting.status', {}, { scopes: ['tting', 'accounts'] }).data
  const name = me?.name || tting?.identity || t('assistant.profile')
  return (
    <button type="button" data-testid="nav-profile" aria-label={t('assistant.profile_open', { name })} className={ME_ROW} onClick={() => go({ screen: 'settings', tab: 'account' })}>
      <span aria-hidden className="inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-ink text-min font-semibold text-bg">
        {name.slice(0, 1).toUpperCase()}
      </span>
      <span className="min-w-0 flex-1 truncate">{name}</span>
    </button>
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
function WorkspacePicker() {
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
          className="no-drag flex h-8 w-full cursor-default items-center gap-2.5 rounded-md px-2.5 text-left text-sub font-medium text-ink hover:bg-hover"
        >
          <span aria-hidden className="inline-flex size-5 shrink-0 items-center justify-center rounded-sm bg-ink text-min font-semibold text-bg">
            {name.slice(0, 1).toUpperCase()}
          </span>
          <span className="min-w-0 flex-1 truncate">{name}</span>
          <ChevronsUpDown aria-hidden className="size-3.5 shrink-0 text-ink2" />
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
