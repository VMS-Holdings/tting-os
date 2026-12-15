// 설정 메뉴 목록. 설정 화면과 ⌘K 바로 가기가 같이 쓴다. 플러그인 · 마켓플레이스 · 배치는 그 화면으로 옮겼다 (옛 주소는 shell/nav.ts 가 잇는다).
export const MENU_IDS = ['account', 'appearance', 'notifications', 'general', 'workspace', 'agents', 'models', 'work', 'vaults', 'connections', 'tools', 'diagnostics', 'advanced'] as const
export type MenuId = (typeof MENU_IDS)[number]
export const isMenu = (s: string | undefined): s is MenuId => (MENU_IDS as readonly string[]).includes(s ?? '')
