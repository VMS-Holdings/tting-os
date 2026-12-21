// 화면 등록표. 셸이 방문한 화면을 숨긴 채 살려 둔다 (keep-alive). 내장 window 화면은 보기 자리 칸으로 그린다 (04 §5-2).
import type * as React from 'react'
import type { ScreenId, ScreenProps } from '../shell/nav'
import ExplorerScreen from './explorer/ExplorerScreen'
import HelpScreen from './help/HelpScreen'
import MailScreen from './mail/MailScreen'
import MarketScreen from './market/MarketScreen'
import PluginScreen from './plugins/PluginScreen'
import PluginsScreen from './plugins/PluginsScreen'
import { slotScreen } from './plugins/ScreenSlot'
import WorkScreen from './work/WorkScreen'
import { ChatsScreen } from './rooms/ChatsScreen'
import RoomsScreen from './rooms/RoomsScreen'
import TasksScreen from './tasks/TasksScreen'

/** 설정은 셸이 화면 자리에 따로 그린다 (다른 화면을 내리지 않게) */
export const SCREENS: Record<Exclude<ScreenId, 'settings'>, React.ComponentType<ScreenProps>> = {
  today: slotScreen('today.view'),
  work: WorkScreen,
  tasks: TasksScreen,
  explorer: ExplorerScreen,
  note: slotScreen('note.view'),
  rooms: RoomsScreen,
  chats: ChatsScreen,
  graph: slotScreen('graph.view'),
  trigger: slotScreen('trigger.view'),
  people: slotScreen('people.view'),
  help: HelpScreen,
  plugins: PluginsScreen,
  plugin: PluginScreen,
  market: MarketScreen,
  mail: MailScreen,
}
