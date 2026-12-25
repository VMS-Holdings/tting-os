// 설정 메뉴 목록. 설정 메뉴 · 설정 화면 · ⌘K 바로 가기가 같이 쓴다. 플러그인 · 마켓플레이스 · 배치는 그 화면으로 옮겼다 (옛 주소는 shell/nav.ts 가 잇는다).
import { Activity, ArrowDownUp, Bell, Bot, Boxes, Briefcase, Cable, Cpu, FlaskConical, type LucideIcon, MonitorSmartphone, Palette, SlidersHorizontal, Stethoscope, Terminal, UserRound, WandSparkles, Wrench } from 'lucide-react'
import type { MsgKey } from '../../i18n'

export const MENU_GROUPS = ['personal', 'work', 'lab', 'connect', 'system'] as const

interface Menu {
  id: string
  group: (typeof MENU_GROUPS)[number]
  icon: LucideIcon
  /** 메뉴에 커서를 올리면 보이는 한 줄 설명 (그 화면 머리의 설명과 같다) */
  desc: MsgKey
  /** 검색에 쓰는 이 메뉴 안의 문구 키 */
  keys: readonly MsgKey[]
}

export const MENUS = [
  { id: 'account', group: 'personal', icon: UserRound, desc: 'settings.menu_desc.account', keys: ['settings.account.tting'] },
  { id: 'remote', group: 'personal', icon: MonitorSmartphone, desc: 'settings.remote.description', keys: ['settings.remote.enable', 'settings.remote.notice'] },
  {
    id: 'appearance',
    group: 'personal',
    icon: Palette,
    desc: 'settings.appearance.description',
    keys: ['settings.appearance.theme', 'settings.appearance.language', 'settings.theme.dark', 'settings.theme.light'],
  },
  {
    id: 'notifications',
    group: 'personal',
    icon: Bell,
    desc: 'settings.notifications.description',
    keys: ['settings.notifications.quiet', 'settings.notifications.approval', 'settings.notifications.result', 'settings.notifications.mail', 'settings.notifications.to_tting'],
  },
  { id: 'assistant', group: 'personal', icon: Bot, desc: 'settings.menu_desc.assistant', keys: ['assistant.persona', 'assistant.name', 'assistant.tone', 'assistant.calling', 'assistant.call', 'assistant.desktop'] },
  { id: 'general', group: 'work', icon: SlidersHorizontal, desc: 'settings.general.description', keys: ['settings.general.autostart', 'settings.general.data_folder', 'settings.general.usage', 'settings.skip_issues', 'settings.link_existing'] },
  { id: 'workspace', group: 'work', icon: Boxes, desc: 'settings.menu_desc.workspace', keys: ['settings.workspace.new', 'settings.workspace.hint'] },
  { id: 'models', group: 'work', icon: Cpu, desc: 'settings.menu_desc.models', keys: ['settings.system_models'] },
  { id: 'work', group: 'work', icon: Briefcase, desc: 'settings.menu_desc.work', keys: ['work.area_chat', 'work.area_task_chat', 'work.area_run', 'work.ask'] },
  { id: 'skills', group: 'work', icon: WandSparkles, desc: 'settings.menu_desc.skills', keys: ['skillhub.layer_roles', 'skillhub.layer_own', 'skillhub.layer_mine', 'skillhub.layer_cli', 'skillhub.tab_usage', 'skillhub.setup_open'] },
  { id: 'lab', group: 'lab', icon: FlaskConical, desc: 'settings.menu_desc.lab', keys: ['lab.prompts', 'lab.skills', 'lab.target_score', 'lab.cases'] },
  { id: 'status', group: 'lab', icon: Activity, desc: 'settings.menu_desc.status', keys: ['settings.account.api_url', 'settings.account.mcp_url'] },
  {
    id: 'connections',
    group: 'connect',
    icon: Cable,
    desc: 'settings.menu_desc.connections',
    keys: ['settings.connections.services', 'settings.task_mcp.title', 'settings.connections.cli', 'settings.connections.custom', 'settings.connections.mail', 'settings.connections.calendar'],
  },
  { id: 'data', group: 'system', icon: ArrowDownUp, desc: 'settings.menu_desc.data', keys: ['settings.data.export_title', 'settings.data.import_title', 'settings.data.ai_title'] },
  { id: 'tools', group: 'system', icon: Terminal, desc: 'settings.menu_desc.tools', keys: ['tools.run_title', 'tools.connect_title'] },
  { id: 'diagnostics', group: 'system', icon: Stethoscope, desc: 'settings.menu_desc.diagnostics', keys: ['settings.doctor'] },
  {
    id: 'advanced',
    group: 'system',
    icon: Wrench,
    desc: 'settings.advanced.description',
    keys: ['settings.advanced.ports', 'settings.advanced.raw', 'settings.advanced.app_port'],
  },
] as const satisfies readonly Menu[]

export type MenuId = (typeof MENUS)[number]['id']
export const MENU_IDS = MENUS.map((m) => m.id)
export const isMenu = (s: string | undefined): s is MenuId => MENU_IDS.some((id) => id === s)
