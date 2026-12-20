// 시연용 폴더 정리: 고정 자료 모드에서 엉망인 폴더를 사내 규칙(날짜_부서_내용, 번호 붙인 폴더)으로 옮겨 적는다. 실제 앱에는 나오지 않는다.
import { call } from '../../api'
import { DEMO } from '../../fixtures/demoWidgets'

const STEP_MS = 260
const wait = (ms: number) => new Promise((r) => window.setTimeout(r, ms))

export const canOrganize = (root: string | undefined, dir: string): boolean => root === DEMO.organize.root && dir === ''

export async function organize(root: string): Promise<number> {
  const plan = DEMO.organize.plan
  for (const name of [...new Set(plan.map((p) => p.dir))]) {
    await call('disk.create', { root, name, kind: 'dir' }).catch(() => undefined)
    await wait(STEP_MS)
  }
  for (const p of plan) {
    await call('disk.rename', { root, path: p.from, name: p.name })
    await wait(STEP_MS)
    await call('disk.transfer', { root, paths: [p.name], to_dir: p.dir })
    await wait(STEP_MS / 2)
  }
  return plan.length
}
