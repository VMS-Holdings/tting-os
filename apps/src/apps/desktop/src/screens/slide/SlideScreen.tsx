// 슬라이드: 마크다운 파일을 `---` 줄에서 장으로 나눠 한 장씩 쓰고 본다.
import { Button, cn, Markdown, ScrollArea } from '@tting-os/ui'
import { Plus, Trash2 } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import type { ScreenProps } from '../../shell/nav'
import { EDITOR, useFileApp, type OpenFile } from '../files/FileApp'
import { joinSlides, slideTitle, splitSlides } from './slides'

function Deck({ file }: { file: OpenFile }) {
  const t = useT()
  const slides = React.useMemo(() => splitSlides(file.text), [file.text])
  const [at, setAt] = React.useState(0)
  const cur = Math.min(at, slides.length - 1)
  const put = (next: string[], to: number) => {
    file.setText(joinSlides(next))
    setAt(to)
  }
  return (
    <div className="flex min-h-0 flex-1">
      <aside className="flex w-48 shrink-0 flex-col border-r border-line">
        <ScrollArea className="min-h-0 flex-1">
          <div className="flex flex-col gap-1 p-2" data-testid="slide-list">
            {slides.map((s, i) => (
              <button
                key={i}
                type="button"
                aria-current={i === cur}
                className={cn('flex h-8 items-center gap-2 rounded-md px-2 text-left text-sub text-ink hover:bg-hover', i === cur && 'bg-selected')}
                onClick={() => setAt(i)}
              >
                <span className="w-5 shrink-0 text-ink2 tabular-nums">{i + 1}</span>
                <span className="min-w-0 flex-1 truncate">{slideTitle(s)}</span>
              </button>
            ))}
          </div>
        </ScrollArea>
        <div className="flex gap-1 border-t border-line p-2">
          <Button size="sm" variant="ghost" aria-label={t('os.slide_add')} data-testid="slide-add" onClick={() => put([...slides.slice(0, cur + 1), t('os.slide_new'), ...slides.slice(cur + 1)], cur + 1)}>
            <Plus />
          </Button>
          <Button
            size="sm"
            variant="ghost"
            aria-label={t('os.slide_delete')}
            disabled={slides.length < 2}
            onClick={() => put(slides.filter((_, i) => i !== cur), Math.max(0, cur - 1))}
          >
            <Trash2 />
          </Button>
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-hover p-6">
          <div className="aspect-video max-h-full w-full max-w-3xl overflow-hidden rounded-lg bg-panel p-8 shadow-pop ring-1 ring-line" data-testid="slide-stage">
            <Markdown>{slides[cur] ?? ''}</Markdown>
          </div>
        </div>
        <div className="h-40 shrink-0 border-t border-line">
          <textarea
            aria-label={t('note.write')}
            spellCheck={false}
            className={EDITOR}
            value={slides[cur] ?? ''}
            onChange={(e) => put(slides.map((s, i) => (i === cur ? e.target.value : s)), cur)}
          />
        </div>
      </div>
    </div>
  )
}

export default function SlideScreen(p: ScreenProps) {
  const t = useT()
  const file = useFileApp('slide', p, t('os.slide_template'))
  return (
    <Screen {...file.frame}>{file.body((f) => <Deck file={f} />)}</Screen>
  )
}
