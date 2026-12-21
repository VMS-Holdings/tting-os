// 설정 화면: 고른 메뉴의 내용만 그린다. 메뉴는 side navigation 자리의 SettingsNav 에 있다.
// 메뉴는 주소 #/settings?tab=<id> 로도 연다. Esc 로 열기 전 화면에 돌아간다.
import * as React from 'react'
import { ErrorLine, ScrollArea } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import { go, type Route } from '../../shell/nav'
import { labRoute, LabPage } from '../lab/LabPage'
import { hubRoute, tabOf } from '../skills/model'
import { SkillsPage } from '../skills/SkillsPage'
import { AdvancedPage } from './AdvancedPage'
import { AppearancePage } from './AppearancePage'
import { AssistantPage } from './AssistantPage'
import { ConnectionsPage } from './ConnectionsPage'
import { DataPage } from './DataPage'
import { DiagnosticsPage } from './DiagnosticsPage'
import { GeneralPage } from './GeneralPage'
import type { MenuId } from './menus'
import { ModelsPage } from './ModelsPage'
import { NotificationsPage } from './NotificationsPage'
import { RemotePage } from './RemotePage'
import { StatusPage } from './StatusPage'
import { ToolsDock } from './ToolsDock'
import { ToolsPage } from './ToolsPage'
import { AccountPage } from './TtingPages'
import { useSettings } from './useSettings'
import { WorkPage } from './WorkPage'
import { WorkspacePage } from './WorkspacePage'

/** 스킬 · 프롬프트/스킬 테스트는 상세가 있어 스스로 화면을 채운다 */
const PAGES: Record<Exclude<MenuId, 'skills' | 'lab'>, React.ComponentType> = {
  account: AccountPage,
  remote: RemotePage,
  appearance: AppearancePage,
  notifications: NotificationsPage,
  assistant: AssistantPage,
  general: GeneralPage,
  workspace: WorkspacePage,
  models: ModelsPage,
  work: WorkPage,
  status: StatusPage,
  connections: ConnectionsPage,
  data: DataPage,
  tools: ToolsPage,
  diagnostics: DiagnosticsPage,
  advanced: AdvancedPage,
}

export function SettingsScreen({ menu, route, onBack }: { menu: MenuId; route: Route; onBack: () => void }) {
  const t = useT()
  const settings = useSettings()
  const Page = menu === 'skills' || menu === 'lab' ? null : PAGES[menu]

  const leave = React.useRef(onBack)
  // 스킬 · 테스트의 상세에서는 Esc 가 목록으로 돌아간다
  leave.current = !route.key ? onBack : menu === 'skills' ? () => go(hubRoute(tabOf(route))) : menu === 'lab' ? () => go(labRoute()) : onBack
  React.useEffect(() => {
    // 떠 있던 창이 Esc 를 받아 닫혔으면(defaultPrevented) 설정은 그대로 둔다
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('[role=dialog],[role=alertdialog],[role=menu],[role=listbox]') && leave.current()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const page = Page ? (
    <ScrollArea key={menu} className="h-full flex-1">
      {settings.error && !settings.data ? (
        <div className="mx-auto w-full max-w-page-form px-screen-x py-8">
          <ErrorLine onRetry={settings.reload} retryLabel={t('common.retry')}>
            {settings.error}
          </ErrorLine>
        </div>
      ) : null}
      <Page />
    </ScrollArea>
  ) : menu === 'lab' ? (
    <LabPage route={route} />
  ) : (
    <SkillsPage route={route} />
  )
  return (
    <Screen title={t('settings.title')}>
      {menu === 'tools' ? <ToolsDock>{page}</ToolsDock> : page}
    </Screen>
  )
}
