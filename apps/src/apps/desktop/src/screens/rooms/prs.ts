// Run 이 낸 PR: 이름표와 목록 순서 (문구를 쓰지 않는 순수 함수)
import type { Run, RunPr } from '../../api-types'
import type { RunGroup } from './runs'

/** Run 이 낸 PR 모두. `prs` 를 모르는 서버에서는 마지막 PR 하나다 */
export const runPrs = (r: Run): RunPr[] => (r.prs?.length ? r.prs : r.pr_url ? [{ url: r.pr_url, state: null }] : [])

/** `https://github.com/acme/shop/pull/12` → `12` */
export const prNumber = (url: string) => /\/pull\/(\d+)\/?$/.exec(url)?.[1] ?? null

export const prLabel = (url: string) => {
  const n = prNumber(url)
  return n ? `PR #${n}` : 'PR'
}

/** 아직 머지되지 않은 PR 이 있다 (Draft · 열림). 상태를 읽지 못한 PR 은 치지 않는다 */
export const prPending = (r: Run) => runPrs(r).some((p) => p.state === 'draft' || p.state === 'open')

/** 묶음 안 순서: 마지막으로 바뀐 것이 위. 「완료」 묶음에서는 머지되지 않은 PR 이 있는 Run 이 먼저다 */
export function sortRuns(list: Run[], group: RunGroup): Run[] {
  const first = (r: Run) => (group === 'done' && prPending(r) ? 0 : 1)
  return [...list].sort((a, b) => first(a) - first(b) || b.updated_at.localeCompare(a.updated_at))
}
