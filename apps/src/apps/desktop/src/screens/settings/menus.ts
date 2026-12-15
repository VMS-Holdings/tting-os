// 설정 메뉴 목록. 설정 화면과 ⌘K 바로 가기가 같이 쓴다.
export const MENU_IDS = ['account', 'appearance', 'notifications', 'general', 'agents', 'models', 'work', 'batch', 'vaults', 'connections', 'plugins', 'marketplace', 'tools', 'diagnostics', 'advanced'] as const
export type MenuId = (typeof MENU_IDS)[number]
export const isMenu = (s: string | undefined): s is MenuId => (MENU_IDS as readonly string[]).includes(s ?? '')
