// 스킬 탭: 디렉토리별 묶음(접을 수 있다)과 그 안의 줄. 같은 폴더를 여러 에이전트가 읽으면 한 줄이다. 줄마다 효과를 두지 않는다.
import { Badge, cn } from '@tting-os/ui'
import { ChevronDown, ChevronRight } from 'lucide-react'
import { useT } from '../../i18n'
import { AgentMarks } from '../../parts/agent-mark'
import { approxTokens } from './format'
import { groupId, shortDir, type SkillGroup, type SkillLine, splitDir } from './model'
import { ColumnHead, DASH, HubRow, Pair, PlaceBadge, SavedBadge, ScorePill, spentText, UsageCell } from './parts'

const COLS = { usage: 'w-36 shrink-0', tokens: 'w-36 shrink-0', score: 'w-16 shrink-0' }

export function SkillColumns() {
  const t = useT()
  return (
    <ColumnHead>
      <span className="min-w-0 flex-1">{t('skillhub.tab_skills')}</span>
      <span className={COLS.usage}>{t('skillhub.col_usage')}</span>
      <span className={COLS.tokens}>{t('skillhub.col_tokens')}</span>
      <span className={cn(COLS.score, 'text-right whitespace-nowrap')}>{t('skillhub.col_score')}</span>
    </ColumnHead>
  )
}

export function SkillGroups({
  shown,
  collapsed,
  onToggle,
  onOpen,
}: {
  shown: { group: SkillGroup; lines: SkillLine[] }[]
  collapsed: ReadonlySet<string>
  onToggle: (id: string) => void
  onOpen: (key: string) => void
}) {
  return (
    <div data-testid="skills-list" className="flex flex-col gap-3">
      {shown.map(({ group, lines }) => (
        <Group key={groupId(group)} group={group} lines={lines} collapsed={collapsed.has(groupId(group))} onToggle={onToggle} onOpen={onOpen} />
      ))}
    </div>
  )
}

function Group({ group, lines, collapsed, onToggle, onOpen }: { group: SkillGroup; lines: SkillLine[]; collapsed: boolean; onToggle: (id: string) => void; onOpen: (key: string) => void }) {
  const t = useT()
  const id = groupId(group)
  return (
    <section data-group={id} data-collapsed={collapsed || undefined}>
      <h3 className="sticky top-0 z-10 bg-bg pb-1 font-normal">
        <button
          type="button"
          aria-expanded={!collapsed}
          onClick={() => onToggle(id)}
          className="flex w-full min-w-0 cursor-default items-center gap-2 rounded-md px-1 py-1 text-left hover:bg-hover focus-visible:-outline-offset-2 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-ink2"
        >
          {collapsed ? <ChevronRight /> : <ChevronDown />}
          {group.dir ? <DirPath dir={group.dir} /> : <span className="truncate text-sub font-medium text-ink">{t('skillhub.source_unknown')}</span>}
          <AgentMarks agents={group.agents} />
          {group.label ? <PlaceBadge label={group.label} /> : null}
          <span data-group-counts className="ml-auto shrink-0 pl-2 text-meta whitespace-nowrap text-ink2 tabular-nums">
            {t('skillhub.group_count', { n: group.lines.length })}
            {group.unused ? <span className="font-medium text-ink">{` · ${t('skillhub.group_unused', { n: group.unused })}`}</span> : null}
          </span>
        </button>
      </h3>
      {collapsed || !lines.length ? null : (
        <div className="divide-y divide-line rounded-lg border border-line bg-panel">
          {lines.map((l) => (
            <SkillRow key={l.key} line={l} marks={l.agents.join() !== group.agents.join()} onOpen={onOpen} />
          ))}
        </div>
      )}
    </section>
  )
}

/** 긴 경로는 앞부분이 줄어들고 끝의 두 마디는 남는다 */
function DirPath({ dir }: { dir: string }) {
  const [head, tail] = splitDir(shortDir(dir))
  return (
    <span data-dir title={dir} className="flex min-w-0 font-mono text-meta font-medium text-ink">
      {head ? <span className="truncate">{head}</span> : null}
      <span className={head ? 'shrink-0' : 'truncate'}>{tail}</span>
    </span>
  )
}

function SkillRow({ line, marks, onOpen }: { line: SkillLine; marks: boolean; onOpen: (key: string) => void }) {
  const t = useT()
  const s = line.skill
  const load = s.load_tokens.description + s.load_tokens.body
  return (
    <HubRow data-skill={line.key} dim={!line.enabled} onOpen={() => onOpen(line.key)}>
      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-sub font-medium text-ink">{s.name}</span>
          {marks ? <AgentMarks agents={line.agents} size="icon" /> : null}
          {line.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
          <SavedBadge saved={s.saved} />
        </div>
        <p className="mt-0.5 truncate text-meta text-ink2">{s.description || t('skillhub.no_description')}</p>
      </div>
      <div className={COLS.usage}>
        <UsageCell use={line.use} reads={line.reads} agents={line.agents} />
      </div>
      <div className={cn(COLS.tokens, 'flex flex-col gap-0.5')}>
        <Pair label={t('skillhub.load_short')}>{load > 0 ? approxTokens(load) : DASH}</Pair>
        <Pair label={t('skillhub.spent_short')}>{spentText(line.tokens)}</Pair>
      </div>
      <div className={cn(COLS.score, 'flex justify-end')}>
        <ScorePill score={s.score} />
      </div>
    </HubRow>
  )
}
