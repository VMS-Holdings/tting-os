// 내장 window 의 화면 보기: 보기 id → 화면. 칸마다 자기 화면만 읽는다.
import * as React from 'react'
import type { ScreenProps } from '../../shell/nav'

export const SCREEN_VIEWS: Record<string, React.LazyExoticComponent<React.ComponentType<ScreenProps>>> = {
  today: React.lazy(() => import('../../screens/today/TodayScreen')),
  people: React.lazy(() => import('../../screens/people/PeopleScreen')),
  note: React.lazy(() => import('../../screens/note/NoteScreen')),
  graph: React.lazy(() => import('../../screens/graph/GraphScreen')),
  trigger: React.lazy(() => import('../../screens/trigger/TriggerScreen')),
}
