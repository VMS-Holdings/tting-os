// 설정 → 연결의 Slack: 내 워크스페이스에 만든 앱의 Client ID 로 로그인한다. 앱 만들기 페이지는 설정이 채워진 채 열린다.
import { Button, Field, Input, MarkedFigure } from '@tting-task-manager/ui'
import { ExternalLink } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import { type MsgKey, useT } from '../../i18n'
import { shotOf } from '../docs/docs-data'

const CLIENT_ID_EXAMPLE = '1234567890123.1234567890123'
/** 서버도 같은 모양만 받는다 (`accounts/src/slack.rs`) */
export const isClientId = (v: string) => /^\d{8,}\.\d{8,}$/.test(v.trim())

/** 단계마다 안내 문서와 같은 그림을 쓴다 (`apps/docs/slack`) */
const STEPS: { text: MsgKey; shots: string[] }[] = [
  { text: 'settings.connections.step.slack_create', shots: ['create', 'install', 'allow'] },
  { text: 'settings.connections.step.slack_copy', shots: ['ready', 'client-id'] },
  { text: 'settings.connections.step.slack_paste', shots: [] },
]

export function SlackApp({ url, value, onChange }: { url: string | null; value: string; onChange: (v: string) => void }) {
  const t = useT()
  const [pictures, setPictures] = React.useState(false)
  return (
    <div className="flex flex-col gap-4">
      <p className="text-sub text-ink2">{t('settings.connections.slack_intro')}</p>
      <ol className="flex flex-col gap-3">
        {STEPS.map((s, i) => (
          <li key={s.text} className="flex items-start gap-2.5">
            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-selected text-meta font-medium text-ink">{i + 1}</span>
            <div className="flex min-w-0 flex-1 flex-col items-start gap-2">
              <p className="text-sub text-ink">{t(s.text)}</p>
              {i === 0 && url ? (
                <Button size="sm" variant="accent" onClick={() => void openUrl(url)}>
                  <ExternalLink />
                  {t('settings.connections.slack_new_app')}
                </Button>
              ) : null}
              {pictures ? s.shots.map((name) => <Shot key={name} name={name} alt={t(s.text)} />) : null}
            </div>
          </li>
        ))}
      </ol>
      <Button size="sm" className="self-start" aria-expanded={pictures} onClick={() => setPictures(!pictures)}>
        {t(pictures ? 'settings.connections.hide_pictures' : 'settings.connections.see_pictures')}
      </Button>
      <Field label={t('settings.connections.client_id')} hint={t('settings.connections.client_id_hint')} htmlFor="connect-client-id">
        <Input id="connect-client-id" autoComplete="off" spellCheck={false} value={value} onChange={(e) => onChange(e.target.value)} placeholder={CLIENT_ID_EXAMPLE} />
      </Field>
    </div>
  )
}

function Shot({ name, alt }: { name: string; alt: string }) {
  const shot = shotOf('slack', `shots/${name}.png`)
  if (!shot?.marks) return null
  return <MarkedFigure className="my-0 w-full" src={shot.url} alt={alt} caption={false} {...shot.marks} />
}
