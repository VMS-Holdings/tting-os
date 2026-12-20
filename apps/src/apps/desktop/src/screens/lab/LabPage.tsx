// 설정 → 프롬프트/스킬 테스트. 목록은 프롬프트(영역 · 역할)와 스킬로 나뉘고, 연 테스트는 `route.key` 다.
import { ErrorLine, ScrollArea, Section, SkeletonList, cn } from '@tting-task-manager/ui'
import type { LabSubject } from '../../api-types'
import { ago, useT } from '../../i18n'
import { modelLabel } from '../../parts/models'
import { roleLabel, useRoles } from '../../parts/roles'
import { useLatest } from '../../shell/data'
import { go, type Route } from '../../shell/nav'
import { isOwnGroup } from '../skills/model'
import { ColumnHead, DASH, FRAME, HubRow, ListBox } from '../skills/parts'
import { Bench } from './Bench'
import { Gap, Score } from './parts'

export const labRoute = (key?: string): Route => ({ screen: 'settings', tab: 'lab', ...(key ? { key } : {}) })

/** 이름과, 그 아래 적는 종류 · 묶음 · 폴더 */
export function useSubjectText() {
  const t = useT()
  const roles = useRoles(true)
  return (s: LabSubject): { name: string; note: string } => {
    if (s.kind === 'role') return { name: roleLabel(s.name, roles), note: t('lab.kind_role') }
    if (s.kind === 'area') return { name: s.name === 'chat' || s.name === 'task_chat' || s.name === 'run' ? t(`work.area_${s.name}`) : s.name, note: t('lab.kind_area') }
    if (s.kind === 'mine') return { name: s.name, note: s.path ?? t('skillhub.tab_library') }
    const group = s.path?.split('/')[0] ?? ''
    // 좁은 칸에서 잘려도 묶음 이름이 남게 앱 이름을 뒤에 둔다
    return { name: s.name, note: isOwnGroup(group) ? `${t(`skillhub.own_${group}`)} · tting-task-manager` : 'tting-task-manager' }
  }
}

export function LabPage({ route }: { route: Route }) {
  const t = useT()
  const q = useLatest('lab.list', {}, { scopes: ['lab', 'skills', 'skillhub', 'settings'], active: !route.key })
  if (route.key) return <Bench key={route.key} id={route.key} />
  const items = q.data?.items ?? []
  const groups = [
    { id: 'prompts', items: items.filter((s) => s.kind === 'area' || s.kind === 'role') },
    { id: 'skills', items: items.filter((s) => s.kind === 'skill' || s.kind === 'mine') },
  ] as const
  return (
    <ScrollArea className="flex-1">
      <div className={cn(FRAME, 'gap-6 py-8')}>
        <div className="flex flex-col gap-1">
          <h1 className="text-title font-semibold text-ink">{t('settings.menu.lab')}</h1>
          <p className="text-sub text-ink2">{t('settings.menu_desc.lab')}</p>
        </div>
        {q.error && !q.data ? (
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {q.error}
          </ErrorLine>
        ) : !q.data ? (
          <SkeletonList rows={6} />
        ) : (
          groups.map((g) => (
            <Section key={g.id} title={t(`lab.${g.id}`)} count={g.items.length}>
              <Subjects id={g.id} items={g.items} />
            </Section>
          ))
        )}
      </div>
    </ScrollArea>
  )
}

const COLS = { target: 'w-16 shrink-0 text-right', now: 'w-36 shrink-0 text-right', best: 'w-64 shrink-0', at: 'w-24 shrink-0 text-right' }

function Subjects({ id, items }: { id: string; items: LabSubject[] }) {
  const t = useT()
  const text = useSubjectText()
  return (
    <div className="flex flex-col gap-1">
      <ColumnHead>
        <span className="min-w-0 flex-1" />
        <span className={COLS.target}>{t('lab.target')}</span>
        <span className={COLS.now}>{t('lab.current')}</span>
        <span className={COLS.best}>{t('lab.closest')}</span>
        <span className={COLS.at}>{t('lab.last_run')}</span>
      </ColumnHead>
      <ListBox data-testid={`lab-${id}`}>
        {items.map((s) => {
          const { name, note } = text(s)
          return (
            <HubRow key={s.id} data-subject={s.id} onOpen={() => go(labRoute(s.id))}>
              <div className="min-w-0 flex-1">
                <div className="truncate text-sub font-medium text-ink">{name}</div>
                <p className="truncate text-meta text-ink2">{note}</p>
              </div>
              <span className={cn(COLS.target, 'text-sub text-ink tabular-nums')}>{s.target}</span>
              <span className={cn(COLS.now, 'flex items-center justify-end gap-2')}>
                {s.current === null ? (
                  <span className="text-meta text-ink2">{s.run_at ? DASH : t('lab.not_run')}</span>
                ) : (
                  <>
                    <Score value={s.current} />
                    <Gap score={s.current} target={s.target} />
                  </>
                )}
              </span>
              <span className={cn(COLS.best, 'flex min-w-0 items-center gap-2')}>
                {s.best ? (
                  <>
                    <Score value={s.best.score} />
                    <span className="min-w-0 truncate text-meta text-ink2">{`${s.best.name || t('lab.current')} · ${modelLabel(s.best.model)}`}</span>
                  </>
                ) : (
                  <span className="text-meta text-ink2">{DASH}</span>
                )}
              </span>
              <span className={cn(COLS.at, 'text-meta text-ink2')}>{s.run_at ? ago(s.run_at) : DASH}</span>
            </HubRow>
          )
        })}
      </ListBox>
    </div>
  )
}
