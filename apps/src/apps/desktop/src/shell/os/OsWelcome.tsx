// 시작 안내: AI 가 연결됐는지 보이고 연결하는 곳과 바탕화면의 설명서로 보낸다. 닫으면 다시 뜨지 않는다.
import { Button } from '@tting-os/ui'
import { BookOpen, Check, Plug, X } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { openFile } from '../../screens/disk/ops'
import { useLatest } from '../data'
import { go } from '../nav'
import { firstRun } from './firstRun'
import { closeWelcome, useOs } from './store'

const LANG_SETTLE_MS = 1500
const named = (id: string) => id.charAt(0).toUpperCase() + id.slice(1)

export function OsWelcome() {
  const t = useT()
  const { welcome } = useOs()
  const guide = t('os.guide_file')
  const text = t('os.guide_text')
  // 저장된 언어는 첫 그림 뒤에 적용된다. 언어가 자리 잡은 뒤의 글로 넣는다
  React.useEffect(() => {
    const id = window.setTimeout(() => firstRun({ name: guide, text }), LANG_SETTLE_MS)
    return () => window.clearTimeout(id)
  }, [guide, text])
  const agents = useLatest('agents.overview', {}, { scopes: ['agents'], skip: !welcome })
  const desk = useLatest('disk.roots', {}, { scopes: ['disk'], skip: !welcome }).data?.items.find((r) => r.builtin)
  if (!welcome) return null
  const on = agents.data?.providers.filter((p) => p.primary) ?? []
  return (
    <section
      aria-label={t('os.welcome_title')}
      data-os-welcome
      className="absolute bottom-4 left-4 flex w-80 flex-col gap-3 rounded-2xl bg-panel/80 p-4 shadow-pop ring-1 ring-line backdrop-blur-2xl"
    >
      <div className="flex items-center gap-2">
        <h2 className="min-w-0 flex-1 truncate text-sub font-semibold text-ink">{t('os.welcome_title')}</h2>
        <Button size="sm" variant="ghost" aria-label={t('common.close')} onClick={closeWelcome} data-testid="os-welcome-close">
          <X />
        </Button>
      </div>
      <div className="flex items-center gap-2">
        {on.length ? <Check className="size-4 shrink-0 text-accent" /> : <Plug className="size-4 shrink-0 text-ink2" />}
        <p className="min-w-0 flex-1 text-sub text-ink" data-testid="os-welcome-ai">
          {on.length ? t('os.welcome_ai_on', { name: on.map((p) => named(p.id)).join(', ') }) : t('os.welcome_ai_off')}
        </p>
        <Button size="sm" variant={on.length ? 'ghost' : 'primary'} onClick={() => go({ screen: 'settings', tab: 'models' })} data-testid="os-welcome-connect">
          {t('os.welcome_connect')}
        </Button>
      </div>
      <div className="flex items-center gap-2">
        <BookOpen className="size-4 shrink-0 text-ink2" />
        <p className="min-w-0 flex-1 text-sub text-ink">{t('os.welcome_guide_desc')}</p>
        <Button size="sm" variant="ghost" disabled={!desk} onClick={() => desk && openFile(desk.path, guide)} data-testid="os-welcome-guide">
          {t('common.open')}
        </Button>
      </div>
    </section>
  )
}
