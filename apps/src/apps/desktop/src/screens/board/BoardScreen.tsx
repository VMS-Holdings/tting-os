// 맨 위 「보드」 보기: 할 일 화면을 보드 보기로 고정한다 (목록 · 보기 바꾸기는 Window → 할 일)
import type { ScreenProps } from '../../shell/nav'
import { TasksView } from '../tasks/TasksScreen'

export default function BoardScreen(p: ScreenProps) {
  return <TasksView {...p} board />
}
