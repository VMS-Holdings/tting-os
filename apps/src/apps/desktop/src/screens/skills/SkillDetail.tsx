// 스킬 상세: 머리 · 숫자 칸 · 에이전트별 사용 · 30일 막대 · 시간별 표 · 토큰 내역 · 만듦새 · 모델 평가 · 구성 파일 · SKILL.md. 보관함 · 내 디렉토리의 스킬은 사용 기록 대신 에이전트별 스위치를 보인다.
import { Badge, Button, ErrorLine, IconButton, KeyValue, Section, SkeletonList } from '@tting-task-manager/ui'
import { Bookmark, ChevronDown, ChevronRight, Copy, FolderOpen } from 'lucide-react'
import * as React from 'react'
import type { HubLibrarySkill, HubSkill, HubSkillDetail } from '../../api-types'
import { useT } from '../../i18n'
import { AgentMark, AgentMarks } from '../../parts/agent-mark'
import { copyText } from '../../shell/clipboard'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import type { HubActions, HubReviews } from './actions'
import { approxTokens, formatBytes, formatTokens } from './format'
import { InstallCell } from './LibraryRows'
import { folderName, type HubTab, hubRoute, isKept, libraryKey, libraryName, type ProviderMap, readsOf, shownAgents, type SkillLine, sourceLabel, useOf } from './model'
import { DASH, day, DayBars, DetailFrame, HubRow, HubRowControls, ListBox, Pair, PlaceBadge, SavedBadge, spentText, StatTile, StatTiles, TokenSplit, UnreadBanner, UsageCell } from './parts'
import { QualitySection, ReviewSection } from './Review'
import { HourSection } from './UsageGrid'

const SKILL_FILE = 'SKILL.md'

interface Props {
  skillKey: string
  tab: HubTab
  /** 목록에서 합친 줄 (같은 폴더를 읽는 에이전트들) */
  line?: SkillLine
  saved?: HubLibrarySkill
  providers: ProviderMap
  active: boolean
  actions: HubActions
  reviews: HubReviews
}

export function SkillDetail(p: Props) {
  const t = useT()
  const q = useLatest('skillhub.skill', { key: p.skillKey }, { active: p.active, scopes: ['skillhub'] })
  return (
    <DetailFrame tab={p.tab}>
      {q.error && !q.data ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : q.data ? (
        <Loaded {...p} d={q.data} inLibrary={isKept(p.skillKey)} />
      ) : (
        <SkeletonList rows={6} />
      )}
    </DetailFrame>
  )
}

/** 빼도 되는 줄: 사용자 폴더에 있고 보관함에 같은 내용이 있다 */
const canTakeOut = (r: HubSkill): r is HubSkill & { path: string } => r.removable && r.saved === 'same' && !!r.path

const inLibraryAs = (r: { path: string }) => ({ key: libraryKey(folderName(r.path)), name: folderName(r.path) })

function Loaded({ d, inLibrary, skillKey, tab, line, saved, providers, active, actions, reviews }: Props & { d: HubSkillDetail; inLibrary: boolean }) {
  const t = useT()
  const s = d.skill
  const agent = providers[s.provider]
  const rows = line?.rows ?? [s]
  const counted = rows.filter((r) => providers[r.provider].token_usage)
  const use = line?.use ?? useOf(s.usage)
  const reads = line?.reads ?? readsOf(s, providers)
  const load = s.load_tokens.description + s.load_tokens.body
  const takeOut = (r: HubSkill & { path: string }) => actions.uninstall(inLibraryAs(r), r.provider, () => go(hubRoute(tab)))
  const loadParts = t('skillhub.stat_load_parts', { description: formatTokens(s.load_tokens.description), body: formatTokens(s.load_tokens.body) })
  const never = !inLibrary && reads && use.total === 0
  const plain = inLibrary || !reads || never
  const byAgent = (
    <Section title={t('skillhub.by_agent')}>
      <ListBox data-testid="skill-agents">
        {rows.map((r) => (
          <HubRow key={r.key} data-agent-row={r.provider} aria-current={r.key === s.key || undefined} className={r.key === s.key ? 'bg-selected' : undefined} onOpen={() => go(hubRoute(tab, r.key))}>
            <div className="flex min-w-0 flex-1 items-center gap-1.5">
              <AgentMark agent={r.provider} />
              <PlaceBadge label={sourceLabel(r.source, r.origin)} />
              {r.enabled ? null : <Badge>{t('skillhub.off')}</Badge>}
            </div>
            <div className="w-36 shrink-0">
              <UsageCell use={useOf(r.usage)} reads={readsOf(r, providers)} agents={[r.provider]} />
            </div>
            <div className="w-36 shrink-0">
              <Pair label={t('skillhub.spent_short')}>{spentText(providers[r.provider].token_usage ? r.usage.tokens : null)}</Pair>
            </div>
            <HubRowControls className="flex w-20 shrink-0 justify-end">
              {canTakeOut(r) ? (
                <Button size="sm" onClick={() => takeOut(r)}>
                  {t('skillhub.take_out_short')}
                </Button>
              ) : null}
            </HubRowControls>
          </HubRow>
        ))}
      </ListBox>
      <p className="mt-2 text-meta text-ink2">{t('skillhub.by_agent_hint')}</p>
    </Section>
  )
  return (
    <>
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <h2 className="mr-1 text-title font-semibold text-ink">{s.name}</h2>
            {inLibrary ? (
              <Badge>{t(libraryName(skillKey) === null ? 'skillhub.layer_mine' : 'skillhub.tab_library')}</Badge>
            ) : (
              <>
                <AgentMarks agents={rows.map((r) => r.provider)} />
                <PlaceBadge label={sourceLabel(s.source, s.origin)} />
                {rows.some((r) => r.enabled) ? null : <Badge>{t('skillhub.off')}</Badge>}
                <SavedBadge saved={s.saved} />
              </>
            )}
          </div>
          <p className="mt-1 text-sub text-ink2">{s.description || t('skillhub.no_description')}</p>
        </div>
        {inLibrary ? null : (
          <div className="flex shrink-0 items-center gap-2">
            {rows.length === 1 && canTakeOut(s) ? (
              <Button disabled={actions.busyWith(inLibraryAs(s), s.provider)} onClick={() => takeOut(s)} data-testid="skill-take-out">
                {t('skillhub.take_out')}
              </Button>
            ) : null}
            {s.path && s.saved !== 'same' ? (
              <Button variant="primary" disabled={actions.busy === `save:${s.key}`} onClick={() => void actions.save(s.key, s.name)} data-testid="skill-save">
                <Bookmark />
                {t('skillhub.to_library')}
              </Button>
            ) : null}
          </div>
        )}
      </div>

      <KeyValue
        rows={[
          ...(inLibrary ? [] : [{ k: t('skillhub.detail_id'), v: <span className="font-mono text-meta">{s.id}</span> }]),
          { k: t('skillhub.detail_path'), v: s.path ? <PathLine path={s.path} skillKey={skillKey} /> : t('skillhub.no_folder') },
          ...(s.path ? [{ k: t('skillhub.detail_contents'), v: t('skillhub.files_lines', { files: s.files, lines: s.lines }) }] : []),
          ...(plain && load > 0 ? [{ k: t('skillhub.stat_load'), v: `${approxTokens(load)} (${loadParts})` }] : []),
          ...(never ? [{ k: t('skillhub.col_usage'), v: <Badge data-use="never">{t('skillhub.never_used')}</Badge> }] : []),
        ]}
      />

      {inLibrary && saved ? (
        <Section title={t('skillhub.installs_title')}>
          <div data-testid="library-installs" className="flex flex-wrap gap-x-2 gap-y-3 rounded-lg border border-line bg-panel px-2 py-3">
            {shownAgents(providers).map((a) => (
              <div key={a} className="flex flex-col items-center gap-1.5">
                <AgentMark agent={a} size="plain" className="text-meta text-ink2" />
                <InstallCell skill={saved} agent={a} here={providers[a].installed} actions={actions} />
              </div>
            ))}
          </div>
          <p className="mt-2 text-meta text-ink2">{t('skillhub.installs_hint')}</p>
        </Section>
      ) : null}
      {inLibrary || reads ? null : <UnreadBanner agent={s.provider} />}
      {plain ? null : (
        <StatTiles>
          <StatTile label={t('skillhub.stat_30d')} value={t('skillhub.calls', { n: use.calls_30d })} />
          <StatTile label={t('skillhub.stat_total')} value={t('skillhub.calls', { n: use.total })} />
          <StatTile label={t('skillhub.stat_last')} value={use.last_used ? day(use.last_used) : DASH} />
          <StatTile
            label={t('skillhub.stat_spent')}
            value={counted.length ? formatTokens(counted.reduce((n, r) => n + r.usage.tokens, 0)) : DASH}
            sub={counted.length ? t('skillhub.stat_cache_read', { n: formatTokens(counted.reduce((n, r) => n + r.usage.cache_read, 0)) }) : t('skillhub.no_token_usage')}
          />
          {load > 0 ? <StatTile label={t('skillhub.stat_load')} value={approxTokens(load)} sub={loadParts} /> : null}
        </StatTiles>
      )}
      {!inLibrary && rows.length > 1 ? byAgent : null}
      {plain ? null : (
        <>
          <Section title={t('skillhub.chart_title')} actions={rows.length > 1 ? <AgentMark agent={s.provider} /> : null}>
            <DayBars days={d.days} tokens={agent.token_usage} />
          </Section>
          <HourSection keys={rows.map((r) => r.key)} active={active} />
          {agent.token_usage ? (
            <Section title={t('skillhub.tokens_title')} actions={rows.length > 1 ? <AgentMark agent={s.provider} /> : null}>
              <TokenSplit tokens={d.tokens} />
            </Section>
          ) : null}
        </>
      )}

      <QualitySection score={s.score} checks={d.checks} />
      <ReviewSection skillKey={skillKey} name={s.name} review={d.review} readable={d.text !== null} reviews={reviews} />

      {s.path ? (
        <Section title={t('skillhub.files_title')} count={s.files}>
          <ul data-testid="skill-files" className="max-h-scroll divide-y divide-line overflow-auto rounded-lg border border-line bg-panel">
            {d.file_list.map((f) => (
              <li key={f.path} className="flex items-center gap-3 px-3.5 py-1.5">
                <span className="min-w-0 flex-1 truncate font-mono text-meta text-ink">{f.path}</span>
                <span className="shrink-0 text-meta text-ink2 tabular-nums">{formatBytes(f.bytes)}</span>
              </li>
            ))}
          </ul>
          {s.files > d.file_list.length ? <p className="mt-2 text-meta text-ink2">{t('skillhub.files_clipped', { shown: d.file_list.length, total: s.files })}</p> : null}
        </Section>
      ) : null}

      {d.text === null ? null : <SkillText text={d.text} />}
    </>
  )
}

function PathLine({ path, skillKey }: { path: string; skillKey: string }) {
  const t = useT()
  return (
    <span className="flex min-w-0 items-center gap-1">
      <span className="min-w-0 truncate font-mono text-meta" title={path}>
        {path}
      </span>
      <IconButton size="sm" label={t('skillhub.copy_path')} onClick={() => void copyText(path)}>
        <Copy />
      </IconButton>
      <IconButton size="sm" label={t('skillhub.open_folder')} onClick={() => void act('skillhub.reveal', { key: skillKey })} data-testid="skill-open-folder">
        <FolderOpen />
      </IconButton>
    </span>
  )
}

function SkillText({ text }: { text: string }) {
  const t = useT()
  const [open, setOpen] = React.useState(false)
  return (
    <Section title={SKILL_FILE}>
      <div className="flex flex-col items-start gap-2">
        <Button size="sm" variant="ghost" aria-expanded={open} onClick={() => setOpen(!open)} data-testid="skill-text-toggle">
          {open ? <ChevronDown /> : <ChevronRight />}
          {t(open ? 'skillhub.text_hide' : 'skillhub.text_show')}
        </Button>
        {open ? (
          <pre data-testid="skill-text" tabIndex={0} className="max-h-pane-xl w-full overflow-auto rounded-lg border border-line bg-panel px-3.5 py-3 font-mono text-meta whitespace-pre-wrap text-ink">
            {text}
          </pre>
        ) : null}
      </div>
    </Section>
  )
}
