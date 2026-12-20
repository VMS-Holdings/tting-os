// 문서: 마크다운 파일을 왼쪽에서 쓰고 오른쪽에서 꾸며진 모습으로 본다.
import { Markdown, ScrollArea } from '@tting-os/ui'
import { useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import type { ScreenProps } from '../../shell/nav'
import { EDITOR, useFileApp } from '../files/FileApp'

export default function DocScreen(p: ScreenProps) {
  const t = useT()
  const file = useFileApp('doc', p, t('os.doc_template'))
  return (
    <Screen {...file.frame}>{file.body((f) => (
        <div className="grid min-h-0 flex-1 grid-cols-2">
          <textarea aria-label={t('note.write')} spellCheck={false} className={EDITOR} value={f.text} onChange={(e) => f.setText(e.target.value)} />
          <ScrollArea className="min-h-0 border-l border-line">
            <div className="p-6" data-testid="doc-preview">
              <Markdown>{f.text}</Markdown>
            </div>
          </ScrollArea>
        </div>
      ))}</Screen>
  )
}
