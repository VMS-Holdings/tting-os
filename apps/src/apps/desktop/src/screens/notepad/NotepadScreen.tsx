// 메모장: 글 파일을 그대로 고친다.
import { useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import type { ScreenProps } from '../../shell/nav'
import { EDITOR, useFileApp } from '../files/FileApp'

export default function NotepadScreen(p: ScreenProps) {
  const t = useT()
  const file = useFileApp('notepad', p)
  return (
    <Screen {...file.frame}>{file.body((f) => <textarea aria-label={t('os.app_notepad')} spellCheck={false} className={EDITOR} value={f.text} onChange={(e) => f.setText(e.target.value)} />)}</Screen>
  )
}
