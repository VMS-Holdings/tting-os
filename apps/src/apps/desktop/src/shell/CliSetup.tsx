// AI CLI 준비 화면: 쓸 수 있는 CLI 가 하나도 없을 때 앱 화면 대신 나온다. 설치와 로그인을 여기서 끝낸다.
import { Badge, Banner, Button, Card, ProviderMark, Spinner } from '@tting-task-manager/ui'
import { Check, ExternalLink } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../api'
import type { CliState } from '../api-types'
import { getLang, type MsgKey, useT } from '../i18n'
import { CodeLine } from '../parts/code-line'
import { providerName } from '../parts/providers'
import { TerminalPane } from '../parts/terminal-pane'
import { useCliReady } from './CliReady'
import { type CliId, type CliPhase, DESKTOP_NAMES, desktopOnly, installCommand, LOGIN_COMMAND, phaseOf, setupGuide } from './clis'
import { act } from './data'
import { closeTerminal, runInTerminal } from './terminal'

/** 터미널에서 돌리는 일. 그 CLI 의 상태가 다음으로 넘어가면 끝난 것이다 */
interface Job {
  id: CliId
  from: CliPhase
}

const WHO: Record<CliId, MsgKey> = { claude: 'shell.cli_claude_who', agy: 'shell.cli_agy_who' }

export function CliSetup({ platform }: { platform: string }) {
  const t = useT()
  const { clis = [], none, closeSetup } = useCliReady()
  const [job, setJob] = React.useState<Job | null>(null)
  const heading = React.useRef<HTMLHeadingElement>(null)
  React.useEffect(() => heading.current?.focus(), [])
  React.useEffect(() => {
    if (job && clis.some((c) => c.id === job.id && phaseOf(c) !== job.from)) setJob(null)
  }, [clis, job])
  const run = (c: CliState, line: string) => {
    setJob({ id: c.id, from: phaseOf(c) })
    runInTerminal(line)
  }
  const stop = () => {
    closeTerminal()
    setJob(null)
  }
  const first = (clis.find((c) => phaseOf(c) === 'login') ?? clis.find(desktopOnly) ?? clis[0])?.id
  return (
    <div data-testid="cli-setup" className="flex min-h-0 flex-1 flex-col items-center overflow-y-auto px-8 pb-12">
      <div className="my-auto flex w-full max-w-page-read flex-col gap-6">
        <div className="flex flex-col gap-2">
          <h1 ref={heading} tabIndex={-1} className="text-title font-semibold text-ink outline-none">
            {t('shell.cli_title')}
          </h1>
          <p className="text-body text-ink2">{t('shell.cli_body')}</p>
        </div>
        <div className="grid grid-cols-2 gap-3">
          {clis.map((c) => (
            <CliCard key={c.id} cli={c} platform={platform} main={none && c.id === first} running={job?.id === c.id} busy={!!job} onRun={(line) => run(c, line)} onStop={stop} />
          ))}
        </div>
        <div className="flex min-h-8 items-center gap-2 text-meta text-ink2">
          {none ? (
            <>
              <Spinner label={t('shell.cli_checking')} className="size-3.5" />
              <span className="flex-1">{t('shell.cli_watching')}</span>
              <Button variant="ghost" size="sm" onClick={closeSetup}>
                {t('shell.cli_skip')}
              </Button>
            </>
          ) : (
            <Button variant="primary" className="ml-auto" onClick={closeSetup}>
              {t('shell.cli_start')}
            </Button>
          )}
        </div>
      </div>
    </div>
  )
}

function CliCard({
  cli: c,
  platform,
  main,
  running,
  busy,
  onRun,
  onStop,
}: {
  cli: CliState
  platform: string
  main: boolean
  running: boolean
  busy: boolean
  onRun: (line: string) => void
  onStop: () => void
}) {
  const t = useT()
  const phase = phaseOf(c)
  const install = installCommand(c.id, platform)
  const variant = main && !busy ? 'primary' : 'secondary'
  const appOnly = desktopOnly(c)
  const badge = phase === 'login' ? t('shell.cli_state_login') : running ? t('shell.cli_state_installing') : t(appOnly ? 'shell.cli_state_desktop' : 'shell.cli_state_missing')
  return (
    <Card data-cli={c.id} data-phase={running && phase === 'missing' ? 'installing' : phase} data-desktop={appOnly || undefined} className="flex min-w-0 flex-col gap-3 p-4">
      <div className="flex items-center gap-2.5">
        <ProviderMark provider={c.id} name={providerName(c.id)} className="size-5" />
        <div className="min-w-0 flex-1">
          <h2 className="text-body font-semibold text-ink">{providerName(c.id)}</h2>
          <p className="truncate text-meta text-ink2">{phase === 'ready' ? (c.account ?? t('shell.cli_signed_in')) : t(WHO[c.id])}</p>
        </div>
        {phase === 'ready' ? (
          <Badge tone="accent">
            <Check className="size-3" />
            {t('shell.cli_state_ready')}
          </Badge>
        ) : (
          <Badge>{badge}</Badge>
        )}
      </div>
      {running ? (
        <>
          <TerminalPane className="h-40 rounded-md border border-line bg-bg px-2 py-1" />
          <Button size="sm" variant="ghost" className="self-start" onClick={onStop}>
            {t('common.cancel')}
          </Button>
        </>
      ) : phase === 'missing' ? (
        <>
          {appOnly ? <Banner tone="warn">{t('shell.cli_desktop_note', DESKTOP_NAMES[c.id])}</Banner> : null}
          <Button variant={variant} disabled={busy} onClick={() => onRun(install)}>
            {t('shell.cli_install')}
          </Button>
          <CodeLine text={install} />
          <Button size="sm" variant="ghost" className="self-start" onClick={() => void openUrl(setupGuide(c.id, getLang()))}>
            {t('shell.cli_guide')}
            <ExternalLink />
          </Button>
        </>
      ) : phase === 'login' ? (
        <Login cli={c} variant={variant} busy={busy} onRun={onRun} />
      ) : (
        <p className="text-meta text-ink2">{t('shell.cli_account_hint')}</p>
      )}
    </Card>
  )
}

function Login({ cli: c, variant, busy, onRun }: { cli: CliState; variant: 'primary' | 'secondary'; busy: boolean; onRun: (line: string) => void }) {
  const t = useT()
  const { reload } = useCliReady()
  if (c.waiting)
    return (
      <div className="flex items-center gap-2 text-meta text-ink2">
        <Spinner label={t('shell.cli_login_waiting')} className="size-3.5" />
        <span aria-hidden className="min-w-0 flex-1">
          {t('shell.cli_login_waiting')}
        </span>
        <Button size="sm" variant="ghost" onClick={() => void act('agents.cancel_login', { provider: c.id }).then(reload)}>
          {t('common.cancel')}
        </Button>
      </div>
    )
  return (
    <>
      <Button variant={variant} disabled={busy} onClick={() => (c.can_login ? void act('agents.login', { provider: c.id }).then(reload) : onRun(LOGIN_COMMAND[c.id]))}>
        {t(c.can_login ? 'shell.cli_login' : 'shell.cli_login_terminal')}
      </Button>
      <p className="text-meta text-ink2">{t('shell.cli_login_hint')}</p>
    </>
  )
}
