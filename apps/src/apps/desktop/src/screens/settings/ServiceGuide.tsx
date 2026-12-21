// 연결 창의 단계 안내: 그 서비스에서 할 일과, 안내 문서와 같은 그림 (`apps/docs/<doc>`).
import { Button, MarkedFigure } from '@tting-task-manager/ui'
import { ExternalLink } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import { type MsgKey, useT } from '../../i18n'
import { shotOf } from '../docs/docs-data'

export interface GuideStep {
  text: MsgKey
  shots: string[]
  /** 이 단계를 하는 페이지 */
  open?: { label: MsgKey; url: string }
  /** 그대로 골라야 하는 값 */
  values?: readonly string[]
}

export function ServiceGuide({ doc, intro, steps }: { doc: string; intro: MsgKey; steps: GuideStep[] }) {
  const t = useT()
  const [pictures, setPictures] = React.useState(false)
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sub text-ink2">{t(intro)}</p>
      <ol className="flex flex-col gap-3">
        {steps.map((s, i) => (
          <li key={s.text} className="flex items-start gap-2.5">
            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-selected text-meta font-medium text-ink">{i + 1}</span>
            <div className="flex min-w-0 flex-1 flex-col items-start gap-2">
              <p className="text-sub text-ink">{t(s.text)}</p>
              {s.values ? (
                <ul className="flex flex-col gap-0.5 font-mono text-meta text-ink">
                  {s.values.map((v) => (
                    <li key={v} className="select-text">
                      {v}
                    </li>
                  ))}
                </ul>
              ) : null}
              {s.open ? (
                <Button size="sm" variant="accent" onClick={() => void openUrl(s.open!.url)}>
                  <ExternalLink />
                  {t(s.open.label)}
                </Button>
              ) : null}
              {pictures ? s.shots.map((name) => <Shot key={name} doc={doc} name={name} alt={t(s.text)} />) : null}
            </div>
          </li>
        ))}
      </ol>
      <Button size="sm" className="self-start" aria-expanded={pictures} onClick={() => setPictures(!pictures)}>
        {t(pictures ? 'settings.connections.hide_pictures' : 'settings.connections.see_pictures')}
      </Button>
    </div>
  )
}

function Shot({ doc, name, alt }: { doc: string; name: string; alt: string }) {
  const shot = shotOf(doc, `shots/${name}.png`)
  if (!shot?.marks) return null
  return <MarkedFigure className="my-0 w-full" src={shot.url} alt={alt} caption={false} {...shot.marks} />
}
