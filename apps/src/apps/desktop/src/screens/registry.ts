// 화면 등록표. 셸이 방문한 화면을 숨긴 채 살려 둔다 (keep-alive). 내장 window 화면은 보기 자리 칸으로 그린다 (04 §5-2).
import type * as React from 'react'
import type { ScreenId, ScreenProps } from '../shell/nav'
import BoardScreen from './board/BoardScreen'
import DocsScreen from './docs/DocsScreen'
import HelpScreen from './help/HelpScreen'
import MailScreen from './mail/MailScreen'
import MarketScreen from './market/MarketScreen'
import PluginScreen from './plugins/PluginScreen'
import PluginsScreen from './plugins/PluginsScreen'
import { slotScreen } from './plugins/ScreenSlot'
import RoomsScreen from './rooms/RoomsScreen'
import TasksScreen from './tasks/TasksScreen'

/** 설정은 셸이 전체 화면으로 따로 그린다 */
export const SCREENS: Record<Exclude<ScreenId, 'settings'>, React.ComponentType<ScreenProps>> = {
  today: slotScreen('today.view'),
  tasks: TasksScreen,
  board: BoardScreen,
  note: slotScreen('note.view'),
  rooms: RoomsScreen,
  graph: slotScreen('graph.view'),
  trigger: slotScreen('trigger.view'),
  people: slotScreen('people.view'),
  help: HelpScreen,
  docs: DocsScreen,
  plugins: PluginsScreen,
  plugin: PluginScreen,
  market: MarketScreen,
  mail: MailScreen,
}
