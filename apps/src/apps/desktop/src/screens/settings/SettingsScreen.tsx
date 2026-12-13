// 설정 (02 §5-1, Paradev 설정 화면): 왼쪽 위 ← 뒤로 · 제목 · 검색, 무리별 메뉴 | 가운데 정렬 본문.
import * as React from 'react'
import { Input, ScrollArea, SidebarItem, SidebarSection } from '@tting-os/ui'
import { ArrowLeft, Bot, Palette, Search, SlidersHorizontal, Wrench } from 'lucide-react'
import { useT } from '../../i18n'
import { AdvancedPage } from './AdvancedPage'
import { AgentsPage } from './AgentsPage'
import { AppearancePage } from './AppearancePage'
import { GeneralPage } from './GeneralPage'

type MenuId = 'appearance' | 'general' | 'agents' | 'advanced'

interface Menu {
  id: MenuId
  group: 'personal' | 'work' | 'system'
  icon: React.ReactNode
  /** 검색에 쓰는 이 메뉴 안의 문구 키 */
  keys: string[]
}

const MENUS: Menu[] = [
  {
    id: 'appearance',
    group: 'personal',
    icon: <Palette />,
    keys: ['settings.appearance.theme', 'settings.appearance.language', 'settings.theme.dark', 'settings.theme.light'],
  },
  { id: 'general', group: 'work', icon: <SlidersHorizontal />, keys: ['settings.general.autostart', 'settings.general.data_folder'] },
  { id: 'agents', group: 'work', icon: <Bot />, keys: ['settings.agents.api_key'] },
  {
    id: 'advanced',
    group: 'system',
    icon: <Wrench />,
    keys: ['settings.advanced.ports', 'settings.advanced.db_mode', 'settings.advanced.raw', 'settings.advanced.app_port'],
  },
]
const GROUPS = ['personal', 'work', 'system'] as const

export function SettingsScreen({ onBack }: { onBack: () => void }) {
  const t = useT()
  const [menu, setMenu] = React.useState<MenuId>('appearance')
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
      <aside className="flex w-pane-sm shrink-0 flex-col gap-2 border-r border-line bg-sidebar px-2 pt-10 pb-2 drag">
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
        {menu === 'appearance' ? <AppearancePage /> : null}
        {menu === 'general' ? <GeneralPage /> : null}
        {menu === 'agents' ? <AgentsPage /> : null}
        {menu === 'advanced' ? <AdvancedPage /> : null}
      </ScrollArea>
    </div>
  )
}
