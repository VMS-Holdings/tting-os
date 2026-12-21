// 진단 실패 띠에 보일 것. 셸이 서버보다 먼저 떠서 첫 검사가 서버를 놓치므로, 한 번 실패한 것은 곧 다시 보고 두 번 내리 실패한 것만 알린다.
import type { DoctorCheck } from '../api-types'

export const CONFIRM_MS = 3_000
export const RETRY_MS = 10_000

const key = (c: DoctorCheck): string => `${c.group}/${c.name}`

/** AI CLI 가 없는 것은 셸이 따로 알린다 (CliReady) */
const OWN_STRIP = ['cli/claude', 'cli/agy']

export const failing = (checks: DoctorCheck[]): DoctorCheck[] => checks.filter((c) => !c.ok && !OWN_STRIP.includes(key(c)))

/** 바로 앞 검사에서도 실패한 것만 */
export function confirmed(before: DoctorCheck[], now: DoctorCheck[]): DoctorCheck[] {
  const seen = new Set(before.map(key))
  return now.filter((c) => seen.has(key(c)))
}
