// 스킬 · MCP 를 가진 코딩 에이전트 여섯: 순서 · 보이는 이름(고유 명사) · 자기 폴더
import type { AgentProvider } from '../api-types'

export const AGENTS: readonly AgentProvider[] = ['claude', 'agy', 'codex', 'grok', 'gemini', 'cursor']
export const AGENT_NAMES: Record<AgentProvider, string> = { claude: 'Claude', agy: 'Antigravity', codex: 'Codex', grok: 'Grok', gemini: 'Gemini CLI', cursor: 'Cursor' }

const HOMES: Record<AgentProvider, string> = { claude: '~/.claude/', agy: '~/.gemini/', codex: '~/.codex/', grok: '~/.grok/', gemini: '~/.gemini/skills/', cursor: '~/.cursor/' }

/** 그 경로가 이 에이전트의 폴더 아래인가 (`~/.agents` 같은 공용 폴더는 누구의 것도 아니다). `~/.gemini` 는 Antigravity 의 것이지만 그 안의 `skills` 는 Gemini CLI 의 것이다 */
export const ownsPath = (agent: AgentProvider, path: string): boolean => path.startsWith(HOMES[agent]) && !(agent === 'agy' && ownsPath('gemini', path))

export const isAgent = (name: string): name is AgentProvider => (AGENTS as readonly string[]).includes(name)

export const inAgentOrder = (list: Iterable<AgentProvider>): AgentProvider[] => {
  const set = new Set(list)
  return AGENTS.filter((a) => set.has(a))
}
