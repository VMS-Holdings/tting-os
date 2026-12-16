// 설정 화면: 고른 메뉴의 내용만 그린다. 메뉴는 side navigation 자리의 SettingsNav 에 있다.
// 메뉴는 주소 #/settings?tab=<id> 로도 연다. Esc 로 열기 전 화면에 돌아간다.
import * as React from 'react'
import { ErrorLine, ScrollArea } from '@tting-os/ui'
import { useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import { AdvancedPage } from './AdvancedPage'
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

const PAGES: Record<MenuId, React.ComponentType> = {
  account: AccountPage,
  appearance: AppearancePage,
  notifications: NotificationsPage,
  general: GeneralPage,
  workspace: WorkspacePage,
  models: ModelsPage,
  work: WorkPage,
  vaults: VaultsPage,
  connections: ConnectionsPage,
  tools: ToolsPage,
  diagnostics: DiagnosticsPage,
  advanced: AdvancedPage,
}

export function SettingsScreen({ menu, onBack }: { menu: MenuId; onBack: () => void }) {
  const t = useT()
  const settings = useSettings()
  const Page = PAGES[menu]

  React.useEffect(() => {
    // 떠 있던 창이 Esc 를 받아 닫혔으면(defaultPrevented) 설정은 그대로 둔다
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('[role=dialog],[role=alertdialog],[role=menu],[role=listbox]') && onBack()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onBack])

  return (
    <Screen head="search" title={t('settings.title')}>
      <ScrollArea key={menu} className="flex-1">
        {settings.error && !settings.data ? (
          <div className="mx-auto w-full max-w-page-form px-screen-x py-8">
            <ErrorLine onRetry={settings.reload} retryLabel={t('common.retry')}>
              {settings.error}
            </ErrorLine>
          </div>
        ) : null}
        <Page />
      </ScrollArea>
    </Screen>
  )
}
