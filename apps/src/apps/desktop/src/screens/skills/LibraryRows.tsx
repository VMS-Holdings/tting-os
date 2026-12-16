// 보관함 탭: 보관한 스킬마다 에이전트별 스위치(켜면 넣기, 끄면 빼기). 다르면 「다시 넣기」, 에이전트가 없으면 흐리게.
import { Badge, Button, IconButton, Switch, cn } from '@tting-os/ui'
import { Trash2 } from 'lucide-react'
import type { AgentProvider, HubLibrarySkill, InstallState } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { AGENT_NAMES, AGENTS } from '../../parts/agents'
import type { HubActions } from './actions'
import { isInstalled, libraryKey, type ProviderMap } from './model'
import { ColumnHead, DASH, day, HubRow, HubRowControls, ListBox, ScorePill } from './parts'

const CELL = 'flex w-24 shrink-0 flex-col items-center gap-1 text-center'

export function LibraryColumns({ providers }: { providers: ProviderMap }) {
  const t = useT()
  return (
    <ColumnHead>
      <span className="min-w-0 flex-1">{t('skillhub.col_library_skill')}</span>
      <span className="w-16 shrink-0 text-right whitespace-nowrap">{t('skillhub.col_score')}</span>
      {AGENTS.map((a) => (
        <span key={a} className={cn('flex w-24 shrink-0 justify-center', !providers[a].installed && 'opacity-60')}>
          <AgentMark agent={a} size="plain" />
        </span>
      ))}
      <span className="w-7 shrink-0" />
    </ColumnHead>
  )
}

export function LibraryRows({ library, providers, actions, onOpen }: { library: HubLibrarySkill[]; providers: ProviderMap; actions: HubActions; onOpen: (key: string) => void }) {
  const t = useT()
  return (
    <ListBox data-testid="library-list">
      {library.map((l) => (
        <HubRow key={l.name} data-library={l.name} onOpen={() => onOpen(libraryKey(l.name))}>
          <div className="min-w-0 flex-1">
            <div className="truncate text-sub font-medium text-ink">{l.name}</div>
            <p className="mt-0.5 truncate text-meta text-ink2">{l.description || t('skillhub.no_description')}</p>
            <p className="mt-0.5 truncate text-min text-ink2">
              {[t('skillhub.saved_on', { date: day(l.saved_at) }), l.origin ? t('skillhub.origin_from', { provider: AGENT_NAMES[l.origin.provider], id: l.origin.id }) : ''].filter(Boolean).join(' · ')}
            </p>
          </div>
          <div className="flex w-16 shrink-0 justify-end">
            <ScorePill score={l.score} />
          </div>
          {AGENTS.map((a) => (
            <InstallCell key={a} name={l.name} agent={a} state={l.installs[a]} here={providers[a].installed} actions={actions} />
          ))}
          <HubRowControls className="flex w-7 shrink-0 justify-end">
            <IconButton label={t('skillhub.library_remove')} onClick={() => actions.remove(l.name)} data-testid="library-delete">
              <Trash2 />
            </IconButton>
          </HubRowControls>
        </HubRow>
      ))}
    </ListBox>
  )
}

/** 스위치 하나: 켜짐 = 그 에이전트의 스킬 폴더에 들어 있음 */
export function InstallCell({ name, agent, state, here, actions }: { name: string; agent: AgentProvider; state: InstallState; here: boolean; actions: HubActions }) {
  const t = useT()
  if (state === 'unavailable')
    return (
      <div data-install={agent} data-state={state} className={cn(CELL, 'text-meta text-ink2 opacity-60')}>
        {here ? <span aria-label={t('skillhub.cannot_install')}>{DASH}</span> : t('skillhub.not_installed')}
      </div>
    )
  return (
    <HubRowControls data-install={agent} data-state={state} className={CELL}>
      <Switch
        checked={isInstalled(state)}
        disabled={actions.busy === `${agent}:${name}`}
        onCheckedChange={(on) => (on ? void actions.install(name, agent) : actions.uninstall(name, agent))}
        aria-label={t('skillhub.install_in', { provider: AGENT_NAMES[agent], name })}
      />
      {state === 'differs' ? (
        <>
          <Badge tone="warn">{t('skillhub.differs')}</Badge>
          <Button variant="link" size="sm" onClick={() => actions.reinstall(name, agent)}>
            {t('skillhub.reinstall')}
          </Button>
        </>
      ) : null}
    </HubRowControls>
  )
}
