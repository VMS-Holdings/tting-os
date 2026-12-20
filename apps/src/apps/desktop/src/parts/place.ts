// 「일할 곳」과 project 이름의 순수 계산 (화면 · 시험이 같이 쓴다).
import type { ProjectInfo, WorkPlace } from '../api-types'
import type { MsgKey } from '../i18n'

const HOME_DIR = /[\\/]\.tting$/

/** 사용자 홈 아래 경로는 `~` 로 줄인다. 셋업 폴더가 `~/.tting` 이 아니면(개발 홈) 그대로 둔다 */
export function tildePath(path: string, setupHome: string | undefined): string {
  if (!setupHome || !HOME_DIR.test(setupHome)) return path
  const home = setupHome.replace(HOME_DIR, '')
  return path === home || path.startsWith(`${home}/`) || path.startsWith(`${home}\\`) ? `~${path.slice(home.length)}` : path
}

const STATE_LABEL: Partial<Record<ProjectInfo['state'], MsgKey>> = { preparing: 'explorer.project_preparing', failed: 'explorer.project_failed', missing: 'explorer.project_missing' }

/** project 가 아직 준비되지 않았을 때의 문구 (준비됐으면 null) */
export const projectStateKey = (state: ProjectInfo['state']): MsgKey | null => STATE_LABEL[state] ?? null

/** `workspace/project` 의 project 이름 */
export const placeName = (p: Pick<WorkPlace, 'project'>): string | null => p.project?.split('/').slice(1).join('/') || null

/** 새 Run 을 청하는 도구(`run_request`)의 승인 카드가 가리키는 할 일 */
export function runRequestTask(tool: string, input: unknown): string | null {
  if (!/(^|_)run_request$/.test(tool) || !input || typeof input !== 'object') return null
  const o = input as Record<string, unknown>
  const ref = o.ref ?? o.task
  return typeof ref === 'string' && ref ? ref : null
}

/** 주소나 경로의 마지막 이름 (`…/web.git` → `web`) */
export const nameFrom = (text: string): string =>
  text
    .trim()
    .replace(/[\\/]+$/, '')
    .split(/[\\/:]/)
    .pop()
    ?.replace(/\.git$/, '') ?? ''
