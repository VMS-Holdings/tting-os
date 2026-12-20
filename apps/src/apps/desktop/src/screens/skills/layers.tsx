// 스킬의 세 층이 같이 쓰는 틀: 접을 수 있는 머리와 설명, 그리고 tting-task-manager 스킬 · 내 디렉토리 층.
import { Badge, Button, EmptyState, ErrorLine, IconButton, Input, SkeletonList } from '@tting-task-manager/ui'
import { Bookmark, ChevronDown, ChevronRight, FolderPlus, X } from 'lucide-react'
import * as React from 'react'
import { inTauri, pickFolder } from '../../api'
import type { HubDir, HubLibrarySkill, OwnSkill } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { SkillEditor } from '../settings/SkillEditor'
import { useSetter } from '../settings/useSettings'
import type { HubActions } from './actions'
import type { Folding } from './collapsed'
import { approxTokens } from './format'
import { LibraryColumns, LibraryRows } from './LibraryRows'
import { filterKept, groupOwn, isOwnGroup, type ProviderMap } from './model'
import { GroupHead, HubRow, ListBox, Pair } from './parts'
import { DirPath } from './SkillRows'

export type LayerId = 'own' | 'mine' | 'cli'

/** 찾는 중이면 접어 둔 것도 펼쳐 맞는 것을 보인다 */
export interface LayerProps {
  q: string
  folding: Folding
  onOpen: (key: string) => void
}

const foldId = (id: string) => `layer:${id}`
const groupFold = (layer: LayerId, id: string) => `${layer}:${id}`
export const isOpen = (folding: Folding, id: string, q: string): boolean => !!q.trim() || !folding.closed.has(id)

export function Layer({ id, counts, actions, q, folding, children }: { id: LayerId; counts?: React.ReactNode; actions?: React.ReactNode; q: string; folding: Folding; children: React.ReactNode }) {
  const t = useT()
  const open = isOpen(folding, foldId(id), q)
  return (
    <section data-layer={id} data-collapsed={!open || undefined} className="flex flex-col gap-3">
      <div className="flex items-center gap-3 border-b border-line pb-2">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => folding.toggle(foldId(id))}
          className="flex min-w-0 flex-1 cursor-default items-center gap-2 rounded-md px-1 py-1 text-left hover:bg-hover focus-visible:-outline-offset-2 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-ink2"
        >
          {open ? <ChevronDown /> : <ChevronRight />}
          <span className="min-w-0 flex-1">
            <h3 className="text-heading font-semibold text-ink">{t(`skillhub.layer_${id}`)}</h3>
            <span className="block text-meta text-ink2">{t(`skillhub.layer_${id}_hint`)}</span>
          </span>
          <span data-layer-counts className="shrink-0 text-meta whitespace-nowrap text-ink2 tabular-nums">
            {counts}
          </span>
        </button>
        {actions}
      </div>
      {open ? children : null}
    </section>
  )
}

/** 첫째 층: tting-task-manager 가 대화 · Run · 자동화에서 쓰는 스킬. 누르면 그 자리에서 고친다 */
export function OwnLayer({ q, folding, onSetup }: Omit<LayerProps, 'onOpen'> & { onSetup: () => void }) {
  const t = useT()
  const list = useLatest('skills.list', {}, { scopes: ['skills', 'settings'] })
  const [editing, setEditing] = React.useState<string | null>(null)
  const items = list.data?.items ?? []
  const groups = groupOwn(items, q)
  const count = groups.reduce((n, g) => n + g.items.length, 0)
  return (
    <Layer id="own" counts={list.data ? t('skillhub.group_count', { n: count }) : undefined} q={q} folding={folding}>
      {list.error ? (
        <ErrorLine onRetry={list.reload} retryLabel={t('common.retry')}>
          {list.error}
        </ErrorLine>
      ) : !list.data ? (
        <SkeletonList rows={4} />
      ) : (
        <div className="flex flex-col gap-1">
          {groups.map((g) => {
            const id = groupFold('own', g.group)
            const open = isOpen(folding, id, q)
            const changed = g.items.filter((s) => s.edited).length
            return (
              <section key={g.group} data-own-group={g.group}>
                <h4 className="font-normal">
                  <GroupHead
                    open={open}
                    onToggle={() => folding.toggle(id)}
                    counts={[t('skillhub.group_count', { n: g.items.length }), changed ? t('skillhub.own_edited', { n: changed }) : ''].filter(Boolean).join(' · ')}
                  >
                    <span className="truncate text-sub font-medium text-ink">{isOwnGroup(g.group) ? t(`skillhub.own_${g.group}`) : g.group}</span>
                  </GroupHead>
                </h4>
                {open ? <OwnRows items={g.items} onOpen={(s) => (s.group === 'agents' ? onSetup() : setEditing(s.id))} /> : null}
              </section>
            )
          })}
        </div>
      )}
      {editing ? <SkillEditor id={editing} onClose={() => setEditing(null)} /> : null}
    </Layer>
  )
}

function OwnRows({ items, onOpen }: { items: OwnSkill[]; onOpen: (s: OwnSkill) => void }) {
  const t = useT()
  return (
    <ListBox className="my-1 divide-y divide-line rounded-lg border border-line bg-panel">
      {items.map((s) => (
        <HubRow key={s.id} data-own={s.id} onOpen={() => onOpen(s)}>
          <div className="min-w-0 flex-1">
            <div className="flex min-w-0 items-center gap-1.5">
              <span className="truncate text-sub font-medium text-ink">{s.name}</span>
              {s.custom || s.edited ? <Badge tone="accent">{t(s.custom ? 'work.skill_custom' : 'work.skill_edited')}</Badge> : null}
            </div>
            <p className="mt-0.5 truncate text-meta text-ink2">{s.description || t('skillhub.no_description')}</p>
          </div>
          <div className="w-28 shrink-0">
            <Pair label={t('skillhub.col_tokens')}>{approxTokens(s.tokens)}</Pair>
          </div>
        </HubRow>
      ))}
    </ListBox>
  )
}

/** 둘째 층: 보관함과 사용자가 더한 디렉토리. 스위치로 CLI 에 넣고 뺀다 */
export function MineLayer({ library, dirs, providers, actions, q, folding, onOpen }: LayerProps & { library: HubLibrarySkill[]; dirs: HubDir[]; providers: ProviderMap; actions: HubActions }) {
  const t = useT()
  const { data, busy, set } = useSetter()
  const [typing, setTyping] = React.useState<string | null>(null)
  const paths = data?.skills.dirs ?? []
  const save = (next: string[]) => set('skills.dirs', next)
  const pick = async () => {
    if (!inTauri) return setTyping('')
    const dir = await pickFolder()
    if (dir) await save([...paths, dir])
  }
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (typing?.trim() && (await save([...paths, typing]))) setTyping(null)
  }
  const groups = [
    { id: 'library', dir: null, skills: filterKept(library, q) },
    ...dirs.map((dir) => ({ id: dir.path, dir, skills: filterKept(dir.skills, q) })),
  ].filter((g) => !q.trim() || g.skills.length > 0)
  const count = groups.reduce((n, g) => n + g.skills.length, 0)
  return (
    <Layer
      id="mine"
      counts={t('skillhub.group_count', { n: count })}
      q={q}
      folding={folding}
      actions={
        <Button size="sm" disabled={busy} onClick={() => void pick()} data-testid="skills-add-dir">
          <FolderPlus />
          {t('skillhub.dir_add')}
        </Button>
      }
    >
      {typing === null ? null : (
        <form onSubmit={(e) => void submit(e)} className="flex items-center gap-2">
          <Input autoFocus className="flex-1 font-mono" value={typing} onChange={(e) => setTyping(e.target.value)} spellCheck={false} aria-label={t('skillhub.dir_path')} placeholder={t('skillhub.dir_path')} />
          <Button type="submit" disabled={busy || !typing.trim()}>
            {t('common.add')}
          </Button>
          <Button variant="ghost" onClick={() => setTyping(null)}>
            {t('common.cancel')}
          </Button>
        </form>
      )}
      {count ? <LibraryColumns providers={providers} /> : null}
      {groups.map(({ id, dir, skills }) => {
        const fold = groupFold('mine', id)
        const open = isOpen(folding, fold, q)
        return (
          <section key={id} data-mine={id}>
            <div className="flex items-center gap-1">
              <h4 className="min-w-0 flex-1 font-normal">
                <GroupHead open={open} onToggle={() => folding.toggle(fold)} counts={t('skillhub.group_count', { n: skills.length })}>
                  {dir ? (
                    <DirPath dir={dir.shown} />
                  ) : (
                    <span className="flex items-center gap-1.5 text-sub font-medium text-ink [&>svg]:size-4 [&>svg]:text-ink2">
                      <Bookmark />
                      {t('skillhub.tab_library')}
                    </span>
                  )}
                  {dir && !dir.found ? <Badge tone="warn">{t('skillhub.dir_missing')}</Badge> : null}
                </GroupHead>
              </h4>
              {dir ? (
                <IconButton size="sm" disabled={busy} label={t('skillhub.dir_remove')} onClick={() => void save(paths.filter((p) => p !== dir.path))}>
                  <X />
                </IconButton>
              ) : null}
            </div>
            {!open || (dir && !dir.found) ? null : skills.length ? (
              <div className="mt-1">
                <LibraryRows skills={skills} providers={providers} actions={actions} onOpen={onOpen} />
              </div>
            ) : (
              <EmptyState compact title={t(dir ? 'skillhub.skills_empty' : 'skillhub.library_empty')} description={t(dir ? 'skillhub.dir_empty_hint' : 'skillhub.library_empty_hint')} />
            )}
          </section>
        )
      })}
    </Layer>
  )
}
