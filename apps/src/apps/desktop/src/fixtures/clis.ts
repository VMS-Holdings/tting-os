// 고정 자료: AI CLI 가 이 컴퓨터에 있고 로그인했는지. 설치는 가짜 터미널이, 로그인은 `agents.login` 이 조금 뒤에 끝낸다.
import type { CliState } from '../api-types'
import { changed } from './changed'
import { DESKTOP_ONLY, NO_CLI, NO_MODEL } from './data'

const INSTALL_MS = 900
const LOGIN_MS = 1500
const ACCOUNT: Record<CliState['id'], string> = { claude: 'work', agy: 'alex@acme.example' }

const cli = (id: CliState['id']): CliState => {
  const signed_in = !NO_CLI && !NO_MODEL
  return { id, installed: !NO_CLI, desktop: DESKTOP_ONLY && id === 'claude', signed_in, account: signed_in ? ACCOUNT[id] : null, can_login: true, waiting: false }
}
export const CLIS: CliState[] = [cli('claude'), cli('agy')]
export const cliOf = (id: string): CliState | undefined => CLIS.find((c) => c.id === id)

/** 공식 설치 명령이면 그 CLI 를 조금 뒤에 설치하고 `done` 을 부른다 */
export function install(line: string, done: () => void): boolean {
  const id = /claude\.ai\/install/.test(line) ? 'claude' : /antigravity\.google\/cli\/install/.test(line) ? 'agy' : null
  if (!id) return false
  setTimeout(() => {
    cliOf(id)!.installed = true
    done()
    changed('agents')
  }, INSTALL_MS)
  return true
}

/** 로그인하지 않은 CLI 의 첫 로그인. 그사이 취소하지 않았으면 끝난다 */
export function signIn(id: string): boolean {
  const c = cliOf(id)
  if (!c || c.signed_in) return false
  c.waiting = true
  changed('agents')
  setTimeout(() => {
    if (!c.waiting) return
    Object.assign(c, { waiting: false, signed_in: true, account: ACCOUNT[c.id] })
    changed('agents')
  }, LOGIN_MS)
  return true
}
