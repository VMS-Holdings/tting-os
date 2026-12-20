// 바탕화면 셸이 창으로 여는 화면의 이름 · 아이콘과 Dock 순서.
import { CircleHelp, FileText, FolderKanban, FolderOpen, ListChecks, type LucideIcon, Mail, MessageSquare, MessagesSquare, NotebookPen, Presentation, Puzzle, Settings, StickyNote, Store, Sun, Table2, Users, Waypoints, Zap } from 'lucide-react'
import type { MsgKey } from '../../i18n'
import type { ScreenId } from '../nav'

export const DOCK: readonly ScreenId[] = ['today', 'tasks', 'rooms', 'disk', 'notepad', 'doc', 'sheet', 'slide', 'note', 'mail', 'market']

export const APP_LABEL: Record<ScreenId, MsgKey> = {
  today: 'shell.nav_today',
  tasks: 'shell.nav_tasks',
  rooms: 'shell.view_chatting',
  explorer: 'explorer.task_folders',
  disk: 'shell.view_explorer',
  notepad: 'os.app_notepad',
  doc: 'os.app_doc',
  sheet: 'os.app_sheet',
  slide: 'os.app_slide',
  chats: 'shell.nav_chats',
  note: 'shell.nav_note',
  mail: 'shell.nav_mail',
  people: 'shell.nav_people',
  trigger: 'shell.nav_trigger',
  graph: 'shell.nav_graph',
  market: 'shell.nav_market',
  plugins: 'shell.nav_plugins',
  plugin: 'shell.nav_plugins',
  help: 'shell.nav_help',
  settings: 'shell.nav_settings',
}

/** 아이콘 바탕의 위아래 색 (Tailwind 가 읽도록 클래스 이름을 그대로 적는다) */
export const APP_TILE: Record<ScreenId, string> = {
  today: 'from-app-amber/75 to-app-amber',
  tasks: 'from-app-coral/75 to-app-coral',
  rooms: 'from-app-green/75 to-app-green',
  explorer: 'from-app-coral/75 to-app-coral',
  disk: 'from-app-blue/75 to-app-blue',
  notepad: 'from-app-amber/75 to-app-amber',
  doc: 'from-app-blue/75 to-app-blue',
  sheet: 'from-app-green/75 to-app-green',
  slide: 'from-app-coral/75 to-app-coral',
  chats: 'from-app-teal/75 to-app-teal',
  note: 'from-app-amber/75 to-app-amber',
  mail: 'from-app-blue/75 to-app-blue',
  people: 'from-app-rose/75 to-app-rose',
  trigger: 'from-app-teal/75 to-app-teal',
  graph: 'from-app-slate/75 to-app-slate',
  market: 'from-app-coral/75 to-app-coral',
  plugins: 'from-app-slate/75 to-app-slate',
  plugin: 'from-app-slate/75 to-app-slate',
  help: 'from-app-slate/75 to-app-slate',
  settings: 'from-app-ink/75 to-app-ink',
}

/** Apps 화면에 보일 화면 */
export const LAUNCHER: readonly ScreenId[] = [...DOCK, 'people', 'trigger', 'graph', 'plugins', 'help', 'settings']

export const APP_ICON: Record<ScreenId, LucideIcon> = {
  today: Sun,
  tasks: ListChecks,
  rooms: MessagesSquare,
  explorer: FolderKanban,
  disk: FolderOpen,
  notepad: StickyNote,
  doc: FileText,
  sheet: Table2,
  slide: Presentation,
  chats: MessageSquare,
  note: NotebookPen,
  mail: Mail,
  people: Users,
  trigger: Zap,
  graph: Waypoints,
  market: Store,
  plugins: Puzzle,
  plugin: Puzzle,
  help: CircleHelp,
  settings: Settings,
}
