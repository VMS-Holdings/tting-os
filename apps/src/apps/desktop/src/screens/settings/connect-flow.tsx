// 서비스를 연결하는 흐름: 연결 창 → 브라우저 로그인이나 코드 창 → 목록 새로 읽기. 설정 → 연결과 할 일 화면의 안내가 같이 쓴다.
import { Button, Dialog, DialogContent, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { fixtureMode, openUrl } from '../../api'
import type { AccountConnection, ConnectOutcome } from '../../api-types'
import { useT } from '../../i18n'
import { CopyButton } from '../../parts/code-line'
import { ConnectDialog, type Way } from './ConnectDialog'

type Device = Extract<ConnectOutcome, { kind: 'device' }>

/** 연결 창이 열린 길. connection 이 있으면 그 연결을 다시 잇는다 */
export interface ConnectTarget {
  kind?: 'mail'
  provider?: string
  setup?: string
  connection?: AccountConnection
}

export interface ConnectFlow {
  open: (to: ConnectTarget) => void
  /** 연결을 시작한 결과를 잇는다. 브라우저에서 마치기를 기다리게 됐으면 true */
  handle: (o: ConnectOutcome | undefined) => Promise<boolean>
  dialogs: React.ReactNode
}

export function useConnectFlow({
  ways,
  mails,
  connections,
  onRecheck,
  onChanged,
}: {
  ways: Way[]
  /** 메일 한 줄에서 고르는 서비스들, 보일 차례대로 */
  mails: Way[]
  /** 로그인이 끝나면 이 목록이 바뀐다. 그때 코드 창을 닫는다 */
  connections: unknown
  onRecheck: () => void
  onChanged: () => void
}): ConnectFlow {
  const t = useT()
  const [target, setTarget] = React.useState<ConnectTarget | null>(null)
  const [device, setDevice] = React.useState<Device | null>(null)
  React.useEffect(() => setDevice(null), [connections])

  const handle = async (o: ConnectOutcome | undefined): Promise<boolean> => {
    if (!o) return false
    // 브라우저를 열지 못해도 로그인은 기다리고 있다. 그 줄의 「브라우저 다시 열기」 · 코드 창의 단추로 다시 연다
    const opened = async (url: string) => {
      if (fixtureMode) return true
      try {
        await openUrl(url)
        return true
      } catch {
        return false
      }
    }
    if (o.kind === 'device') {
      setDevice(o)
      await opened(o.verification_uri)
      return false
    }
    if (o.kind === 'browser') {
      if (await opened(o.url)) toast(t('settings.connections.continue_in_browser'), { level: 'info' })
      else toast(t('settings.connections.browser_not_opened'), { level: 'error' })
    }
    onChanged()
    return o.kind === 'browser'
  }

  const opened = target && (target.kind ? mails : ways.filter((w) => w.provider === target.provider && w.setup.id === target.setup))
  const dialogs = (
    <>
      {opened?.length ? (
        <ConnectDialog ways={opened} connection={target?.connection} onRecheck={onRecheck} onClose={() => setTarget(null)} onOutcome={(o) => void handle(o)} />
      ) : null}
      {device ? <DeviceDialog device={device} onClose={() => setDevice(null)} /> : null}
    </>
  )
  return { open: setTarget, handle, dialogs }
}

function DeviceDialog({ device, onClose }: { device: Device; onClose: () => void }) {
  const t = useT()
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('settings.connections.device_title')}
        description={t('settings.connections.device_body')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.close')}</Button>
            <Button variant="primary" onClick={() => void openUrl(device.verification_uri)}>
              {t('settings.connections.open_page')}
            </Button>
          </>
        }
      >
        <div className="flex items-center justify-center gap-2">
          <p className="font-mono text-title font-semibold tracking-widest text-ink">{device.user_code}</p>
          <CopyButton text={device.user_code} />
        </div>
      </DialogContent>
    </Dialog>
  )
}
