// 보관함 · 내 디렉토리의 스킬: 줄마다 에이전트별 스위치(켜면 넣기, 끄면 빼기). 다르면 「다시 넣기」, 에이전트가 없으면 흐리게.
import { Badge, Button, IconButton, Switch, cn } from '@tting-task-manager/ui'
import { Trash2 } from 'lucide-react'
import type { AgentProvider, HubLibrarySkill } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark } from '../../parts/agent-mark'
import { AGENT_NAMES } from '../../parts/agents'
import type { HubActions } from './actions'
import { isInstalled, libraryName, type ProviderMap, shownAgents } from './model'
import { ColumnHead, DASH, day, HubRow, HubRowControls, ListBox, ScorePill } from './parts'

const CELL = 'flex w-24 shrink-0 flex-col items-center gap-1 text-center'
/** 에이전트가 이보다 많으면 칸을 좁히고 칸 이름은 기호만 남긴다 */
const WIDE_CELLS = 4
const NARROW = 'w-16 [&_button]:whitespace-normal'

export function LibraryColumns({ providers }: { providers: ProviderMap }) {
  const t = useT()
  const agents = shownAgents(providers)
  const narrow = agents.length > WIDE_CELLS
  return (
    <ColumnHead>
      <span className="min-w-0 flex-1">{t('skillhub.tab_skills')}</span>
      <span className="w-16 shrink-0 text-right whitespace-nowrap">{t('skillhub.col_score')}</span>
      <div className={cn('flex shrink-0', !narrow && 'gap-4')}>
        {agents.map((a) => (
          <span key={a} className={cn('flex shrink-0 justify-center', narrow ? 'w-16' : 'w-24', !providers[a].installed && 'opacity-60')}>
            <AgentMark agent={a} size={narrow ? 'icon' : 'plain'} />
          </span>
        ))}
      </div>
      <span className="w-7 shrink-0" />
    </ColumnHead>
  )
}

export function LibraryRows({ skills, providers, actions, onOpen }: { skills: HubLibrarySkill[]; providers: ProviderMap; actions: HubActions; onOpen: (key: string) => void }) {
  const t = useT()
  const agents = shownAgents(providers)
  const narrow = agents.length > WIDE_CELLS
  return (
    <ListBox>
      {skills.map((l) => (
        <HubRow key={l.key} data-kept={l.key} onOpen={() => onOpen(l.key)}>
          <div className="min-w-0 flex-1">
            <div className="truncate text-sub font-medium text-ink">{l.name}</div>
            <p className="mt-0.5 truncate text-meta text-ink2">{l.description || t('skillhub.no_description')}</p>
            {libraryName(l.key) === null ? null : (
              <p className="mt-0.5 truncate text-min text-ink2">
                {[t('skillhub.saved_on', { date: day(l.saved_at) }), l.origin ? t('skillhub.origin_from', { provider: AGENT_NAMES[l.origin.provider], id: l.origin.id }) : ''].filter(Boolean).join(' · ')}
              </p>
            )}
          </div>
          <div className="flex w-16 shrink-0 justify-end">
            <ScorePill score={l.score} />
          </div>
          <div className={cn('flex shrink-0 items-center', !narrow && 'gap-4')}>
            {agents.map((a) => (
              <InstallCell key={a} skill={l} agent={a} here={providers[a].installed} actions={actions} className={narrow ? NARROW : undefined} />
            ))}
          </div>
          <HubRowControls className="flex w-7 shrink-0 justify-end">
            {libraryName(l.key) === null ? null : (
              <IconButton label={t('skillhub.library_remove')} onClick={() => actions.remove(l.name)} data-testid="library-delete">
                <Trash2 />
              </IconButton>
            )}
          </HubRowControls>
        </HubRow>
      ))}
    </ListBox>
  )
}

/** 스위치 하나: 켜짐 = 그 에이전트의 스킬 폴더에 들어 있음 */
export function InstallCell({ skill, agent, here, actions, className }: { skill: HubLibrarySkill; agent: AgentProvider; here: boolean; actions: HubActions; className?: string }) {
  const t = useT()
  const state = skill.installs[agent]
  if (state === 'unavailable')
    return (
      <div data-install={agent} data-state={state} className={cn(CELL, 'text-meta text-ink2 opacity-60', className)}>
        {here ? <span aria-label={t('skillhub.cannot_install')}>{DASH}</span> : t('skillhub.not_installed')}
      </div>
    )
  return (
    <HubRowControls data-install={agent} data-state={state} className={cn(CELL, className)}>
      <Switch
        checked={isInstalled(state)}
        disabled={actions.busyWith(skill, agent)}
        onCheckedChange={(on) => (on ? void actions.install(skill, agent) : actions.uninstall(skill, agent))}
        aria-label={t('skillhub.install_in', { provider: AGENT_NAMES[agent], name: skill.name })}
      />
      {state === 'differs' ? (
        <>
          <Badge tone="warn">{t('skillhub.differs')}</Badge>
          <Button variant="link" size="sm" onClick={() => actions.reinstall(skill, agent)}>
            {t('skillhub.reinstall')}
          </Button>
        </>
      ) : null}
    </HubRowControls>
  )
}
