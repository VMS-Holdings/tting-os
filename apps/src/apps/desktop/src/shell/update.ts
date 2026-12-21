// 앱 업데이트. 데스크톱 메인이 새 버전을 받아 설치해 두고, 화면은 그 상태를 보여 주고 다시 시작을 청한다.
import * as React from 'react'
import { onUpdate, updateStatus } from '../api'
import type { UpdateStatus } from '../api-types'

const REPO = 'https://github.com/VMS-Holdings/tting-task-manager'

/** 받고 있거나 받아 둔 새 버전 */
export type Update = UpdateStatus & { phase: Exclude<UpdateStatus['phase'], 'idle'>; version: string }

/** 지금 버전에서 새 버전까지 바뀐 것. 릴리스 태그는 `app-v<버전>` 이다 */
export const changesUrl = (current: string, version: string): string => `${REPO}/compare/app-v${current}...app-v${version}`

export const shown = (s: UpdateStatus | null): Update | null => (s && s.phase !== 'idle' && s.version ? (s as Update) : null)

/** 새 버전이 없으면 null */
export function useUpdate(): Update | null {
  const [status, setStatus] = React.useState<UpdateStatus | null>(null)
  React.useEffect(() => {
    let off: (() => void) | undefined
    let gone = false
    void onUpdate(setStatus).then((f) => (gone ? f() : (off = f)))
    // 먼저 온 이벤트가 더 새 상태다
    void updateStatus().then((s) => !gone && setStatus((cur) => cur ?? s))
    return () => {
      gone = true
      off?.()
    }
  }, [])
  return shown(status)
}
