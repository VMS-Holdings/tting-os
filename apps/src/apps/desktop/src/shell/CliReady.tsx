// AI CLI 준비 상태 하나를 셸 전체가 같이 본다. 처음 켰을 때 쓸 수 있는 CLI 가 없으면 준비 화면(CliSetup)을 연다.
import * as React from 'react'
import type { CliState } from '../api-types'
import { noneReady } from './clis'
import { useLatest } from './data'

/** 준비 화면이 떠 있는 동안 */
const WATCH_MS = 3_000
/** 준비 없이 둘러보는 동안 */
const IDLE_MS = 15_000

interface CliReady {
  clis: CliState[] | undefined
  none: boolean
  /** 준비 화면이 떠 있다. 아직 모르면 null */
  setup: boolean | null
  openSetup: () => void
  closeSetup: () => void
  reload: () => void
}

const Ctx = React.createContext<CliReady>({ clis: undefined, none: false, setup: null, openSetup: () => {}, closeSetup: () => {}, reload: () => {} })

export const useCliReady = () => React.useContext(Ctx)

export function CliReadyProvider({ children }: { children: React.ReactNode }) {
  const [pollMs, setPollMs] = React.useState<number>()
  const { data, reload } = useLatest('agents.clis', {}, { scopes: ['agents'], pollMs })
  const [setup, setSetup] = React.useState<boolean | null>(null)
  const clis = data?.items
  const none = noneReady(clis)
  React.useEffect(() => {
    // 쓰던 중에 없어지면 화면을 가리지 않는다. 띠만 보인다
    if (clis) setSetup((now) => now ?? none)
  }, [clis, none])
  const next = setup ? WATCH_MS : none ? IDLE_MS : undefined
  React.useEffect(() => setPollMs(next), [next])
  const value = React.useMemo(() => ({ clis, none, setup, openSetup: () => setSetup(true), closeSetup: () => setSetup(false), reload }), [clis, none, setup, reload])
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>
}
