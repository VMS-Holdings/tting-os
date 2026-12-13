// 스크럼 글 고치기: 그 자리에서 고치면 잠시 뒤 app.scrum_save (빈 글이면 만든 글로 돌아간다)
import { Button, CopyBlock, toast } from '@tting-os/ui'
import { Copy, RefreshCw } from 'lucide-react'
import * as React from 'react'
import { call, errorText } from '../api'
import { useT } from '../i18n'
import { act } from '../shell/data'
import { copyText } from '../shell/clipboard'
import { debounce } from '../shell/debounce'

const SCRUM_SAVE_MS = 700

type Kind = 'morning' | 'evening'

export function ScrumEditor({
  handle,
  kind,
  initial,
  empty,
  canRegen,
  testId,
}: {
  /** 없으면 나 */
  handle?: string
  kind: Kind
  initial: string | null | undefined
  empty: string
  /** 다시 만들기 (나만) */
  canRegen?: boolean
  testId?: string
}) {
  const t = useT()
  const [text, setText] = React.useState(initial ?? '')
  const [status, setStatus] = React.useState<'idle' | 'dirty' | 'saving' | 'saved'>('idle')
  const dirty = React.useRef(false)

  // 서버 글이 바뀌면 (고치는 중이 아닐 때만) 따라간다
  React.useEffect(() => {
    if (!dirty.current) setText(initial ?? '')
  }, [initial])

  const save = React.useMemo(
    () =>
      debounce((v: string) => {
        setStatus('saving')
        call('app.scrum_save', { ...(handle ? { handle } : {}), kind, text: v })
          .then(() => {
            dirty.current = false
            setStatus('saved')
          })
          .catch((e: unknown) => {
            setStatus('dirty')
            toast(t('common.error', { message: errorText(e) }), { level: 'error' })
          })
      }, SCRUM_SAVE_MS),
    [handle, kind, t],
  )
  // 떠날 때 기다리던 저장은 바로
  React.useEffect(() => () => save.flush(), [save])

  const onChange = (v: string) => {
    dirty.current = true
    setText(v)
    setStatus('dirty')
    save(v)
  }

  const regen = async () => {
    save.cancel()
    const r = await act('app.scrum', { kind })
    if (!r) return
    // 만든 글로 되돌린다 (저장본 지우기)
    await act('app.scrum_save', { ...(handle ? { handle } : {}), kind, text: '' })
    dirty.current = false
    setText(r.text)
    setStatus('idle')
  }

  return (
    <div data-testid={testId} data-save-state={status}>
      <CopyBlock
        editable
        label={t('common.scrum_edit')}
        placeholder={empty}
        text={text}
        onTextChange={onChange}
        status={status === 'saving' || status === 'dirty' ? t('common.auto_saving') : status === 'saved' ? t('common.auto_saved') : null}
        actions={
          <>
            {canRegen ? (
              <Button size="sm" variant="ghost" onClick={() => void regen()}>
                <RefreshCw />
                {t('today.scrum_make')}
              </Button>
            ) : null}
            <Button size="sm" disabled={!text} onClick={() => void copyText(text)}>
              <Copy />
              {t('common.copy_for_slack')}
            </Button>
          </>
        }
      />
    </div>
  )
}
