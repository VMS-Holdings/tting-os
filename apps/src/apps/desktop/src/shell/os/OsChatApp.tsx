// 대화 창의 안쪽: 왼쪽에 할 일 대화와 일반 대화를 섹션으로 나눈 목록 하나, 오른쪽에 고른 종류의 화면과 입력.
import type * as React from 'react'
import { ChatSidebar, SharedRoomList } from '../../screens/rooms/RoomsScreen'
import type { Route, ScreenId } from '../nav'
import { OsScreenStack } from './OsScreenStack'
import { type ChatScreen, GROUPS } from './windows'

interface Props {
  /** 이 창이 보고 있는 자리 (지금 화면이 아니면 마지막으로 본 자리) */
  route: Route
  active: boolean
  tab: ChatScreen
  opened: ReadonlySet<ScreenId>
  renderScreen: (id: ChatScreen) => React.ReactNode
  /** 할 일 · 대화 입력. 이 창이 지금 화면일 때만 온다 */
  float: React.ReactNode
}

export function OsChatApp({ route, active, tab, opened, renderScreen, float }: Props) {
  return (
    <div data-os-chat className="flex min-h-0 flex-1">
      <ChatSidebar route={route} active={active} />
      <div className="relative min-w-0 flex-1">
        <SharedRoomList.Provider value>
          <OsScreenStack screens={GROUPS.rooms} tab={tab} opened={opened} renderScreen={renderScreen} />
        </SharedRoomList.Provider>
        {float}
      </div>
    </div>
  )
}
