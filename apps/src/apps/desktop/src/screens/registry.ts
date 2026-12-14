// 화면 등록표. 셸이 방문한 화면을 숨긴 채 살려 둔다 (keep-alive).
import type * as React from 'react'
import type { ScreenId, ScreenProps } from '../shell/nav'
import DocsScreen from './docs/DocsScreen'
import GraphScreen from './graph/GraphScreen'
import HelpScreen from './help/HelpScreen'
import MarketScreen from './market/MarketScreen'
import NoteScreen from './note/NoteScreen'
import PeopleScreen from './people/PeopleScreen'
import PluginScreen from './plugins/PluginScreen'
import PluginsScreen from './plugins/PluginsScreen'
import RoomsScreen from './rooms/RoomsScreen'
import TasksScreen from './tasks/TasksScreen'
import TodayScreen from './today/TodayScreen'
import TriggerScreen from './trigger/TriggerScreen'

/** 설정은 셸이 전체 화면으로 따로 그린다 */
export const SCREENS: Record<Exclude<ScreenId, 'settings'>, React.ComponentType<ScreenProps>> = {
  today: TodayScreen,
  tasks: TasksScreen,
  note: NoteScreen,
  rooms: RoomsScreen,
  graph: GraphScreen,
  trigger: TriggerScreen,
  people: PeopleScreen,
  help: HelpScreen,
  docs: DocsScreen,
  plugins: PluginsScreen,
  plugin: PluginScreen,
  market: MarketScreen,
}
