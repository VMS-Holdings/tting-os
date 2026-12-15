// 설정: 맨 위 제목 줄, 그 아래 무리별 메뉴 칸 | 가운데 정렬 본문. 셸 틀(사이드바 · heading) 안에서 열린다.
// 메뉴는 주소 #/settings?tab=<id> 로도 연다. Esc 로 열기 전 화면에 돌아간다.
import * as React from 'react'
import { ErrorLine, Input, ScrollArea, SidebarItem, SidebarSection, Tooltip } from '@tting-os/ui'
import { Bell, Boxes, Briefcase, Cable, Cpu, Database, KeyRound, Palette, Search, SlidersHorizontal, Stethoscope, Terminal, UserRound, Wrench } from 'lucide-react'
import { type MsgKey, useT } from '../../i18n'
import { ScreenHeader } from '../../parts/screen-header'
import { AdvancedPage } from './AdvancedPage'
import { AgentsPage } from './AgentsPage'
import { AppearancePage } from './AppearancePage'
import { ConnectionsPage } from './ConnectionsPage'
import { DiagnosticsPage } from './DiagnosticsPage'
import { GeneralPage } from './GeneralPage'
import type { MenuId } from './menus'
import { ModelsPage } from './ModelsPage'
import { NotificationsPage } from './NotificationsPage'
import { ToolsPage } from './ToolsPage'
import { AccountPage } from './TtingPages'
import { VaultsPage } from './VaultsPage'
import { useSettings } from './useSettings'
import { WorkPage } from './WorkPage'
import { WorkspacePage } from './WorkspacePage'


interface Menu {
  id: MenuId
  group: 'personal' | 'work' | 'connect' | 'system'
  icon: React.ReactNode
  /** 메뉴에 커서를 올리면 보이는 한 줄 설명 (그 화면 머리의 설명과 같다) */
  desc: MsgKey
  /** 검색에 쓰는 이 메뉴 안의 문구 키 */
  keys: MsgKey[]
}

const MENUS: Menu[] = [
  { id: 'account', group: 'personal', icon: <UserRound />, desc: 'settings.menu_desc.account', keys: ['settings.account.tting', 'settings.account.api_url'] },
  {
    id: 'appearance',
    group: 'personal',
    icon: <Palette />,
    desc: 'settings.appearance.description',
    keys: ['settings.appearance.theme', 'settings.appearance.language', 'settings.theme.dark', 'settings.theme.light'],
  },
  {
    id: 'notifications',
    group: 'personal',
    icon: <Bell />,
    desc: 'settings.notifications.description',
    keys: ['settings.notifications.quiet', 'settings.notifications.approval', 'settings.notifications.result', 'settings.notifications.mail'],
  },
  { id: 'general', group: 'work', icon: <SlidersHorizontal />, desc: 'settings.general.description', keys: ['settings.general.autostart', 'settings.general.data_folder'] },
  { id: 'workspace', group: 'work', icon: <Boxes />, desc: 'settings.menu_desc.workspace', keys: ['settings.workspace.new', 'settings.workspace.hint'] },
  { id: 'agents', group: 'work', icon: <KeyRound />, desc: 'settings.agents.description', keys: ['settings.agents.api_key'] },
  { id: 'models', group: 'work', icon: <Cpu />, desc: 'settings.menu_desc.models', keys: ['settings.system_models', 'settings.chat_models'] },
  { id: 'work', group: 'work', icon: <Briefcase />, desc: 'settings.menu_desc.work', keys: ['work.roles', 'work.area_run'] },
  { id: 'vaults', group: 'work', icon: <Database />, desc: 'settings.menu_desc.vaults', keys: ['settings.vaults_hint', 'settings.vault_add'] },
  {
    id: 'connections',
    group: 'connect',
    icon: <Cable />,
    desc: 'settings.menu_desc.connections',
    keys: ['settings.connections.services', 'settings.connections.custom', 'settings.connections.my_app', 'settings.connections.shared_oauth'],
  },
  { id: 'tools', group: 'system', icon: <Terminal />, desc: 'settings.menu_desc.tools', keys: ['tools.run_title', 'tools.connect_title'] },
  { id: 'diagnostics', group: 'system', icon: <Stethoscope />, desc: 'settings.menu_desc.diagnostics', keys: ['settings.doctor'] },
  {
    id: 'advanced',
    group: 'system',
    icon: <Wrench />,
    desc: 'settings.advanced.description',
    keys: ['settings.advanced.ports', 'settings.advanced.raw', 'settings.advanced.app_port'],
  },
]
const GROUPS = ['personal', 'work', 'connect', 'system'] as const

export function SettingsScreen({ menu, onMenu, onBack }: { menu: MenuId; onMenu: (m: MenuId) => void; onBack: () => void }) {
  const t = useT()
  const setMenu = onMenu
  const settings = useSettings()
  const [q, setQ] = React.useState('')

  React.useEffect(() => {
    // 떠 있던 창이 Esc 를 받아 닫혔으면(defaultPrevented) 설정은 그대로 둔다
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('[role=dialog],[role=alertdialog],[role=menu],[role=listbox]') && onBack()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onBack])

  const needle = q.trim().toLowerCase()
  const visible = MENUS.filter(
    (m) => !needle || [`settings.menu.${m.id}` as const, m.desc, ...m.keys].some((k) => t(k).toLowerCase().includes(needle)),
  )

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScreenHeader title={t('settings.title')} />
      <div className="flex min-h-0 flex-1">
        <nav aria-label={t('settings.title')} className="flex w-pane-xs shrink-0 flex-col gap-2 border-r border-line px-2 pt-3 pb-2">
          <div className="px-1">
            <Input
              size="sm"
              icon={<Search />}
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder={t('settings.search_placeholder')}
              aria-label={t('settings.search_placeholder')}
            />
          </div>
          <ScrollArea className="flex-1">
            {GROUPS.map((g) => {
              const items = visible.filter((m) => m.group === g)
              if (items.length === 0) return null
              return (
                <SidebarSection key={g} title={t(`settings.group.${g}`)}>
                  {items.map((m) => (
                    <Tooltip key={m.id} side="right" content={t(m.desc)}>
                      <SidebarItem icon={m.icon} active={menu === m.id} onClick={() => setMenu(m.id)} data-menu={m.id}>
                        {t(`settings.menu.${m.id}`)}
                      </SidebarItem>
                    </Tooltip>
                  ))}
                </SidebarSection>
              )
            })}
            {visible.length === 0 ? <p className="px-2.5 py-2 text-meta text-ink2">{t('settings.no_results', { query: q })}</p> : null}
          </ScrollArea>
        </nav>
        <ScrollArea className="flex-1">
          {settings.error && !settings.data ? (
            <div className="mx-auto w-full max-w-page-form px-6 py-8">
              <ErrorLine onRetry={settings.reload} retryLabel={t('common.retry')}>
                {settings.error}
              </ErrorLine>
            </div>
          ) : null}
          {menu === 'account' ? <AccountPage /> : null}
          {menu === 'appearance' ? <AppearancePage /> : null}
          {menu === 'notifications' ? <NotificationsPage /> : null}
          {menu === 'general' ? <GeneralPage /> : null}
          {menu === 'workspace' ? <WorkspacePage /> : null}
          {menu === 'agents' ? <AgentsPage /> : null}
          {menu === 'advanced' ? <AdvancedPage /> : null}
          {menu === 'connections' ? <ConnectionsPage /> : null}
          {menu === 'models' ? <ModelsPage /> : null}
          {menu === 'work' ? <WorkPage /> : null}
          {menu === 'vaults' ? <VaultsPage /> : null}
          {menu === 'tools' ? <ToolsPage /> : null}
          {menu === 'diagnostics' ? <DiagnosticsPage /> : null}
        </ScrollArea>
      </div>
    </div>
  )
}

