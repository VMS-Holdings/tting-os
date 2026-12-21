// 답을 쓰는 일이 있을 때 앱을 끝내려 하면 묻는다. 트레이에 두면 창만 닫히고 일은 계속된다 (src-tauri quit.rs)
import { Button, Dialog, DialogContent } from '@tting-task-manager/ui'
import * as React from 'react'
import { onShellEvent, quitAnswer } from '../api'
import { useT } from '../i18n'

export function QuitDialog() {
  const t = useT()
  const [n, setN] = React.useState(0)
  React.useEffect(() => {
    let off: (() => void) | undefined
    let gone = false
    void onShellEvent<number>('tting-task-manager://quit', setN).then((f) => (gone ? f() : (off = f)))
    return () => {
      gone = true
      off?.()
    }
  }, [])
  const answer = (quit: boolean) => {
    setN(0)
    void quitAnswer(quit)
  }
  return (
    <Dialog open={n > 0} onOpenChange={(o) => !o && setN(0)}>
      <DialogContent
        title={t('shell.quit_title', { n })}
        description={t('shell.quit_body')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={() => answer(true)}>{t('shell.quit_now')}</Button>
            <Button variant="primary" autoFocus onClick={() => answer(false)}>
              {t('shell.quit_keep')}
            </Button>
          </>
        }
      />
    </Dialog>
  )
}
