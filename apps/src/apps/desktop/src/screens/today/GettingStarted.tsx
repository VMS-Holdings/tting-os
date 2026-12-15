// 처음 켰을 때의 「시작하기」: 네 단계. 끝남은 서버가 실제 상태로 판정한다 (`app.setup`).
import { Badge, Button, Card, IconButton, cn } from '@tting-os/ui'
import { Check, X } from 'lucide-react'
import type { StartState, StartStep } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { providerName } from '../../parts/providers'
import { shellAction } from '../../shell/actions'
import { CONNECTIONS, go } from '../../shell/nav'
import { EXPLORER_HOME } from '../../shell/views'
import { SETUP_STEPS, setupProgress } from './today'

const TITLE: Record<StartStep, MsgKey> = { connect: 'today.setup_connect', model: 'today.setup_model', task: 'today.setup_task', folder: 'today.setup_folder' }
const BUTTON: Record<StartStep, MsgKey> = { connect: 'today.setup_connect_go', model: 'today.setup_model_go', task: 'today.setup_task_go', folder: 'today.setup_folder_go' }

const OPEN: Record<StartStep, () => void> = {
  connect: () => go(CONNECTIONS),
  model: () => go({ screen: 'settings', tab: 'models' }),
  task: () => shellAction('new_task'),
  folder: () => go(EXPLORER_HOME),
}

export function GettingStarted({ state, onClose }: { state: StartState; onClose: () => void }) {
  const t = useT()
  const { done, next } = setupProgress(state)
  const about = (k: StartStep): string => {
    if (k === 'connect') return t('today.setup_connect_desc')
    if (k === 'task') return t('today.setup_task_desc')
    if (k === 'folder') return t('today.setup_folder_desc')
    if (state.model) return t('today.setup_model_found', { name: providerName(state.model.provider) })
    const found = state.installed[0]
    return found ? t('today.setup_model_installed', { name: providerName(found) }) : t('today.setup_model_none')
  }
  return (
    <section data-testid="getting-started" className="flex max-w-page-read flex-col">
      <div className="flex h-8 items-center gap-2">
        <h2 className="text-sub font-semibold text-ink">{t('today.setup')}</h2>
        <span className="text-meta tabular-nums text-ink2">{t('shell.tour_progress', { n: done, total: SETUP_STEPS.length })}</span>
        <div className="flex-1" />
        <IconButton size="sm" label={t('today.setup_close')} onClick={onClose}>
          <X />
        </IconButton>
      </div>
      <Card className="divide-y divide-line">
        {SETUP_STEPS.map((k, i) => {
          const finished = state.steps[k]
          return (
            <div key={k} data-step={k} data-done={finished} className="flex items-center gap-3 px-3 py-3">
              <span
                aria-hidden
                className={cn('flex size-6 shrink-0 items-center justify-center rounded-full border border-input text-meta tabular-nums text-ink2 [&_svg]:size-3.5', finished && 'bg-muted')}
              >
                {finished ? <Check /> : i + 1}
              </span>
              <div className="min-w-0 flex-1">
                <div className="text-sub font-semibold text-ink">{t(TITLE[k])}</div>
                <div className="mt-0.5 text-meta text-ink2">{about(k)}</div>
              </div>
              {finished ? (
                <Badge>{t('today.setup_done')}</Badge>
              ) : (
                <Button size="sm" variant={k === next ? 'primary' : 'secondary'} onClick={OPEN[k]}>
                  {t(BUTTON[k])}
                </Button>
              )}
            </div>
          )
        })}
      </Card>
    </section>
  )
}
