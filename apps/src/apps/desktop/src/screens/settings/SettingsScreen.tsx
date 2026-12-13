// 설정 (02 §5-1, Paradev 설정 화면): 왼쪽 위 ← 뒤로 · 제목 · 검색, 무리별 메뉴 | 가운데 정렬 본문.
// 메뉴는 주소 #/settings?tab=<id> 로도 연다.
import * as React from 'react'
import { Input, ScrollArea, SidebarItem, SidebarSection } from '@tting-os/ui'
import { ArrowLeft, Bot, Briefcase, Cable, Cpu, Database, Layers, Palette, Puzzle, Search, SlidersHorizontal, Stethoscope, Store, Terminal, UserRound, Wrench } from 'lucide-react'
import { useT } from '../../i18n'
import { AdvancedPage } from './AdvancedPage'
import { AgentTab } from './AgentTab'
import { AgentsPage } from './AgentsPage'
import { AppearancePage } from './AppearancePage'
import { BatchTab } from './BatchTab'
import { ConnectionsPage } from './ConnectionsPage'
import { DiagnosticsTab } from './DiagnosticsTab'
import { GeneralPage } from './GeneralPage'
import { PluginsPage } from './PluginsPage'
import { ToolsTab } from './ToolsTab'
import { AccountPage, MarketplacePage } from './TtingPages'
import { VaultsTab } from './VaultsTab'
import { WorkTab } from './WorkTab'
import { SettingsPage } from './parts'

const MENU_IDS = ['account', 'appearance', 'general', 'agents', 'models', 'work', 'batch', 'vaults', 'connections', 'plugins', 'marketplace', 'tools', 'diagnostics', 'advanced'] as const
export type MenuId = (typeof MENU_IDS)[number]
export const isMenu = (s: string | undefined): s is MenuId => (MENU_IDS as readonly string[]).includes(s ?? '')

interface Menu {
  id: MenuId
  group: 'personal' | 'work' | 'connect' | 'system'
  icon: React.ReactNode
  /** 검색에 쓰는 이 메뉴 안의 문구 키 */
  keys: string[]
}

const MENUS: Menu[] = [
  { id: 'account', group: 'personal', icon: <UserRound />, keys: ['settings.account.tting', 'settings.account.api_url'] },
  {
    id: 'appearance',
    group: 'personal',
    icon: <Palette />,
    keys: ['settings.appearance.theme', 'settings.appearance.language', 'settings.theme.dark', 'settings.theme.light'],
  },
  { id: 'general', group: 'work', icon: <SlidersHorizontal />, keys: ['settings.general.autostart', 'settings.general.data_folder'] },
  { id: 'agents', group: 'work', icon: <Bot />, keys: ['settings.agents.api_key'] },
  { id: 'models', group: 'work', icon: <Cpu />, keys: ['settings.system_models', 'settings.chat_models'] },
  { id: 'work', group: 'work', icon: <Briefcase />, keys: ['work.roles', 'work.area_run'] },
  { id: 'batch', group: 'work', icon: <Layers />, keys: ['batch.loops', 'batch.bulk_title'] },
  { id: 'vaults', group: 'work', icon: <Database />, keys: ['settings.vaults'] },
  {
    id: 'connections',
    group: 'connect',
    icon: <Cable />,
    keys: ['settings.connections.services', 'settings.connections.custom', 'settings.connections.my_app', 'settings.connections.shared_oauth'],
  },
  { id: 'plugins', group: 'connect', icon: <Puzzle />, keys: ['plugins.settings_channel', 'plugins.settings_auto_update'] },
  {
    id: 'marketplace',
    group: 'connect',
    icon: <Store />,
    keys: ['settings.marketplace.cloud_runs', 'settings.marketplace.show_cloud_only', 'settings.marketplace.auto_check_updates'],
  },
  { id: 'tools', group: 'system', icon: <Terminal />, keys: ['tools.run_title', 'tools.connect_title'] },
  { id: 'diagnostics', group: 'system', icon: <Stethoscope />, keys: ['settings.doctor', 'settings.kg_title'] },
  {
    id: 'advanced',
    group: 'system',
    icon: <Wrench />,
    keys: ['settings.advanced.ports', 'settings.advanced.db_mode', 'settings.advanced.raw', 'settings.advanced.app_port'],
  },
]
const GROUPS = ['personal', 'work', 'connect', 'system'] as const

export function SettingsScreen({ menu, onMenu, onBack }: { menu: MenuId; onMenu: (m: MenuId) => void; onBack: () => void }) {
  const t = useT()
  const setMenu = onMenu
  const [q, setQ] = React.useState('')

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onBack()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onBack])

  const needle = q.trim().toLowerCase()
  const visible = MENUS.filter(
    (m) => !needle || [`settings.menu.${m.id}`, ...m.keys].some((k) => t(k).toLowerCase().includes(needle)),
  )

  return (
    <div className="flex min-h-0 flex-1">
      <aside className="flex w-pane-sm shrink-0 flex-col gap-2 border-r border-line bg-sidebar px-2 pt-10 pb-2 app-drag">
        <SidebarItem icon={<ArrowLeft />} onClick={onBack}>
          {t('common.action.back')}
        </SidebarItem>
        <h1 className="px-2.5 pt-2 text-heading font-semibold text-ink">{t('settings.title')}</h1>
        <div className="px-1 no-drag">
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
                  <SidebarItem key={m.id} icon={m.icon} active={menu === m.id} onClick={() => setMenu(m.id)}>
                    {t(`settings.menu.${m.id}`)}
                  </SidebarItem>
                ))}
              </SidebarSection>
            )
          })}
          {visible.length === 0 ? <p className="px-2.5 py-2 text-meta text-ink2">{t('settings.no_results', { query: q })}</p> : null}
        </ScrollArea>
      </aside>
      <ScrollArea className="flex-1">
        {menu === 'account' ? <AccountPage /> : null}
        {menu === 'appearance' ? <AppearancePage /> : null}
        {menu === 'general' ? <GeneralPage /> : null}
        {menu === 'agents' ? <AgentsPage /> : null}
        {menu === 'advanced' ? <AdvancedPage /> : null}
        {menu === 'connections' ? <ConnectionsPage /> : null}
        {menu === 'plugins' ? <PluginsPage /> : null}
        {menu === 'marketplace' ? <MarketplacePage /> : null}
        {menu === 'models' ? <Ported menu={menu} body={<AgentTab active />} /> : null}
        {menu === 'work' ? <Ported menu={menu} body={<WorkTab active />} /> : null}
        {menu === 'batch' ? <Ported menu={menu} body={<BatchTab active />} /> : null}
        {menu === 'vaults' ? <Ported menu={menu} body={<VaultsTab active />} /> : null}
        {menu === 'tools' ? <Ported menu={menu} body={<ToolsTab active />} /> : null}
        {menu === 'diagnostics' ? <Ported menu={menu} body={<DiagnosticsTab active />} /> : null}
      </ScrollArea>
    </div>
  )
}

/** 카드 묶음으로 된 메뉴: 같은 페이지 머리 아래 그대로 둔다 */
function Ported({ menu, body }: { menu: MenuId; body: React.ReactNode }) {
  const t = useT()
  return (
    <SettingsPage title={t(`settings.menu.${menu}`)} description={t(`settings.menu_desc.${menu}`)}>
      {body}
    </SettingsPage>
  )
}
