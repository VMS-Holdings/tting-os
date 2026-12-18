import * as React from 'react'
import type { DoctorCheck } from '../api-types'
import { useLatest } from './data'
import { CONFIRM_MS, confirmed, failing, RETRY_MS } from './doctor'

/** 진단 실패 띠에 보일 검사 (doctor.ts) */
export function useDoctorFailures(): DoctorCheck[] {
  const [pollMs, setPollMs] = React.useState<number>()
  const { data } = useLatest('doctor.run', {}, { pollMs })
  const [runs, setRuns] = React.useState<{ before: DoctorCheck[]; now: DoctorCheck[] }>({ before: [], now: [] })
  React.useEffect(() => {
    if (data) setRuns((r) => ({ before: r.now, now: failing(data.checks) }))
  }, [data])
  const shown = confirmed(runs.before, runs.now)
  const next = runs.now.length === 0 ? undefined : shown.length ? RETRY_MS : CONFIRM_MS
  React.useEffect(() => setPollMs(next), [next])
  return shown
}
