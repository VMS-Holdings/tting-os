// AI CLI(Claude Code · Antigravity)를 쓸 수 있는지와, OS 마다 다른 공식 설치 명령.
import type { CliState } from '../api-types'

export type CliId = CliState['id']
export type CliPhase = 'missing' | 'login' | 'ready'

export const phaseOf = (c: CliState): CliPhase => (!c.installed ? 'missing' : c.signed_in ? 'ready' : 'login')

/** 데스크탑 앱만 있고 CLI 가 없다. 문구에 넣을 두 이름 */
export const DESKTOP_NAMES: Record<CliId, { app: string; cli: string }> = { claude: { app: 'Claude', cli: 'Claude Code' }, agy: { app: 'Antigravity', cli: 'Antigravity CLI' } }
export const desktopOnly = (c: CliState): boolean => !c.installed && c.desktop

/** 쓸 수 있는 CLI 가 하나도 없다. 아직 모르면 false */
export const noneReady = (clis: CliState[] | undefined): boolean => !!clis && !clis.some((c) => c.signed_in)

const engineOf = (model: string): CliId => (model.startsWith('agy:') ? 'agy' : 'claude')

export const modelReady = (clis: CliState[] | undefined, model: string | null): boolean => !!model && !!clis?.some((c) => c.id === engineOf(model) && c.signed_in)

// ref: https://code.claude.com/docs/en/setup · https://antigravity.google/docs/getting-started/?tab=cli
const INSTALL: Record<CliId, { sh: string; ps: string }> = {
  claude: { sh: 'curl -fsSL https://claude.ai/install.sh | bash', ps: 'irm https://claude.ai/install.ps1 | iex' },
  agy: { sh: 'curl -fsSL https://antigravity.google/cli/install.sh | bash', ps: 'irm https://antigravity.google/cli/install.ps1 | iex' },
}

/** `platform` 은 설정이 주는 이름(`macos-arm64` · `windows-x64` …) */
export const installCommand = (id: CliId, platform: string): string => INSTALL[id][platform.startsWith('windows') ? 'ps' : 'sh']

/** 앱이 브라우저 로그인을 띄우지 못하는 OS 에서 터미널로 하는 로그인 */
export const LOGIN_COMMAND: Record<CliId, string> = { claude: 'claude auth login', agy: 'agy login' }

export const setupGuide = (id: CliId, lang: string): string =>
  id === 'agy' ? 'https://antigravity.google/docs/getting-started/?tab=cli' : `https://code.claude.com/docs/${lang === 'ko' || lang === 'ja' ? lang : 'en'}/setup`
