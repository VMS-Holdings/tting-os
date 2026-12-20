// 설정이 열려 있는 동안 앱 메뉴 대신 보이는 side navigation: 앱으로 돌아가기 → 설정 검색 → 무리별 메뉴.
import { Input, SidebarItem, SidebarSection, Tooltip } from '@tting-task-manager/ui'
import { ArrowLeft, Search } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { go } from '../../shell/nav'
import { NavFrame } from '../../shell/Sidebar'
import { MENU_GROUPS, type MenuId, MENUS } from './menus'

export function SettingsNav({ menu, onBack, windowButtons }: { menu: MenuId; onBack: () => void; windowButtons: boolean }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const needle = q.trim().toLowerCase()
  const visible = MENUS.filter((m) => !needle || [`settings.menu.${m.id}` as const, m.desc, ...m.keys].some((k) => t(k).toLowerCase().includes(needle)))

  return (
    <NavFrame label={t('settings.title')} windowButtons={windowButtons}>
      <div className="shrink-0 px-2">
        <SidebarSection>
          <SidebarItem icon={<ArrowLeft />} shortcut="Esc" onClick={onBack} data-testid="settings-back">
            {t('settings.back_to_app')}
          </SidebarItem>
        </SidebarSection>
        <Input size="sm" icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('settings.search_placeholder')} aria-label={t('settings.search_placeholder')} />
      </div>
      <div data-settings-menus className="min-h-0 flex-1 overflow-y-auto px-2 py-1.5">
        {MENU_GROUPS.map((g) => {
          const items = visible.filter((m) => m.group === g)
          if (items.length === 0) return null
          return (
            <SidebarSection key={g} title={t(`settings.group.${g}`)}>
              {items.map((m) => (
                <Tooltip key={m.id} side="right" content={t(m.desc)}>
                  <SidebarItem icon={<m.icon />} active={menu === m.id} onClick={() => go({ screen: 'settings', tab: m.id })} data-menu={m.id}>
                    {t(`settings.menu.${m.id}`)}
                  </SidebarItem>
                </Tooltip>
              ))}
            </SidebarSection>
          )
        })}
        {visible.length === 0 ? <p className="px-2.5 py-2 text-meta text-ink2">{t('settings.no_results', { query: q })}</p> : null}
      </div>
    </NavFrame>
  )
}
