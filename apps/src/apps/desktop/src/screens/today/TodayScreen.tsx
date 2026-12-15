// Today: 요약 · 5칸 보드 · Waiting · Check · Scrum · 하단 할 일 입력칸
import {
  Banner,
  Button,
  Card,
  ChoiceTile,
  EmptyState,
  ErrorLine,
  IconButton,
  KanbanBoard,
  KanbanColumn,
  ListRow,
  PageHeader,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  Stat,
  Dot,
  toast,
} from '@tting-os/ui'
import { Check, GitMerge, MessagesSquare, Pin, RefreshCw, X } from 'lucide-react'
import * as React from 'react'
import { BOARD_COLUMNS, type BoardColumn, type Item, type KnowledgePending } from '../../api-types'
import { ago, getLang, type MsgKey, useT } from '../../i18n'
import { MergeBar, useMerge } from '../../parts/merge'
import { moveTask, StatusName, TaskCard } from '../../parts/task'
import { act, useLatest } from '../../shell/data'
import { pushUndoRef } from '../../shell/undo'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { REQUESTS } from '../tasks/filter'
import { ScrumEditor } from '../../parts/scrum'
import { ChatSheet } from './ChatSheet'
import { TaskComposer } from './TaskComposer'

export default function TodayScreen({ active }: ScreenProps) {
  const t = useT()
  const today = useLatest('app.today', {}, { active, scopes: ['tasks'] })
  const pending = useLatest('knowledge.pending', {}, { active, scopes: ['knowledge'] })
  const merge = useMerge()
  const [chatOpen, setChatOpen] = React.useState(false)
  const [dismissed, setDismissed] = React.useState<string[]>([])
  const checkRef = React.useRef<HTMLDivElement>(null)
  const waitingRef = React.useRef<HTMLDivElement>(null)
  const reveal = (r: React.RefObject<HTMLDivElement | null>) => r.current?.scrollIntoView({ behavior: 'smooth', block: 'start' })
  const d = today.data

  const finish = async (it: Item) => {
    if ((await act('app.finish', { ref: it.ref })) === undefined) return
    pushUndoRef(t('today.finished'), it.ref)
    today.reload()
  }

  const findCard = (ref: string): Item | undefined => (d ? BOARD_COLUMNS.flatMap((c) => d.board[c]).find((i) => i.ref === ref) : undefined)
  const onDrop = (col: BoardColumn) => (ref: string) => {
    const it = findCard(ref)
    if (!it || it.status === col) return
    // 낙관적으로 옮겨 두고 서버 결과로 다시 그린다
    today.set((prev) => {
      if (!prev) return prev
      const board = { ...prev.board }
      for (const c of BOARD_COLUMNS) board[c] = c === col ? [{ ...it, status: col }, ...prev.board[c]] : prev.board[c].filter((x) => x.ref !== ref)
      return { ...prev, board }
    })
    void moveTask(it, col).then(today.reload)
  }

  const dateLabel = new Date().toLocaleDateString(getLang(), { month: 'long', day: 'numeric', weekday: 'long' })
  const allCards = d ? BOARD_COLUMNS.flatMap((c) => d.board[c]) : []

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('shell.nav_today')}
        description={dateLabel}
        actions={
          <>
            <Button size="sm" variant={merge.on ? 'accent' : 'secondary'} onClick={merge.on ? merge.stop : merge.start}>
              <GitMerge />
              {t('tasks.merge_mode')}
            </Button>
            <Button size="sm" onClick={() => setChatOpen(true)}>
              <MessagesSquare />
              {t('today.chat')}
            </Button>
            <IconButton label={t('common.refresh')} onClick={() => (today.reload(), pending.reload())}>
              <RefreshCw />
            </IconButton>
          </>
        }
      />
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-5 px-6 pt-5 pb-8">
          {today.error ? <ErrorLine onRetry={today.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}: {today.error}</ErrorLine> : null}

          <div className="grid grid-cols-3 gap-5">
            <Stat label={t('today.requests')} value={d?.summary.requests ?? '–'} tone="accent" onClick={() => go({ screen: 'tasks', tab: REQUESTS })} />
            <Stat label={t('today.check')} value={pending.data ? toCheck(pending.data).total : '–'} tone="warn" onClick={() => reveal(checkRef)} />
            <Stat label={t('today.waiting')} value={d?.waiting.length ?? '–'} tone="idle" onClick={() => reveal(waitingRef)} />
          </div>

          {merge.on ? <MergeBar m={merge} items={allCards} onDone={today.reload} /> : null}

          {/* 리뷰 칸에서 끝낼지 묻는 카드 */}
          {d?.board.in_review
            .filter((it) => it.meta.finish_ask && !dismissed.includes(it.ref))
            .map((it) => (
              <Banner
                key={it.ref}
                tone="accent"
                title={t('today.finish_ask')}
                onDismiss={() => setDismissed((x) => [...x, it.ref])}
                dismissLabel={t('common.close')}
                actions={
                  <>
                    <Button size="sm" variant="ghost" onClick={() => go(taskRoute(it.ref))}>
                      {t('common.open')}
                    </Button>
                    <Button size="sm" variant="primary" onClick={() => void finish(it)}>
                      {t('common.done')}
                    </Button>
                  </>
                }
              >
                {it.title}
              </Banner>
            ))}

          {!d ? (
            <SkeletonList rows={5} />
          ) : (
            <KanbanBoard data-tour="board" rows={Math.max(...BOARD_COLUMNS.map((c) => d.board[c].length))}>
              {BOARD_COLUMNS.map((col) => (
                <KanbanColumn
                  key={col}
                  title={<StatusName status={col} />}
                  count={d.board[col].length}
                  onDropRef={merge.on ? undefined : onDrop(col)}
                  empty={t('today.column_empty')}
                >
                  {d.board[col].map((it) => (
                    <TaskCard
                      key={it.ref}
                      item={it}
                      merge={merge.cardProps(it)}
                      extra={
                        it.auto_closed ? (
                          <div className="mt-1.5 flex items-center gap-2 text-meta text-ink2">
                            <span>{t('today.auto_closed')}</span>
                            <Button
                              size="sm"
                              variant="link"
                              onClick={(e) => {
                                e.stopPropagation()
                                void moveTask(it, 'todo').then(today.reload)
                              }}
                            >
                              {t('today.reopen')}
                            </Button>
                          </div>
                        ) : it.meta.finish_ask ? (
                          <div className="mt-1.5 flex items-center gap-1.5 text-meta text-ink2">
                            <Dot tone="accent" />
                            {t('today.finish_ask')}
                          </div>
                        ) : null
                      }
                    />
                  ))}
                </KanbanColumn>
              ))}
            </KanbanBoard>
          )}

          <div className="grid grid-cols-3 gap-5">
            <div ref={waitingRef} className="min-w-0 scroll-mt-4">
            <Section title={t('today.waiting')} count={d?.waiting.length}>
              <Card className="p-1">
                {d && d.waiting.length === 0 ? <EmptyState compact title={t('today.waiting_empty')} /> : null}
                {d?.waiting.map((w) => (
                  <ListRow
                    key={w.ref}
                    leading={<Dot tone="idle" label={t('today.waiting')} />}
                    title={w.title ?? ''}
                    subtitle={typeof w.meta.waiting_for === 'string' ? w.meta.waiting_for : w.source}
                    meta={ago(w.updated_at)}
                    onClick={() => go(taskRoute(w.ref))}
                  />
                ))}
              </Card>
            </Section>
            </div>
            <div ref={checkRef} className="min-w-0 scroll-mt-4">
              <CheckSection data={pending.data} reload={pending.reload} />
            </div>
            <ScrumSection initial={d?.scrum} />
          </div>

        </div>
      </ScrollArea>
      <div data-tour="composer" className="border-t border-line">
        <TaskComposer />
      </div>
      <ChatSheet open={chatOpen} onOpenChange={setChatOpen} />
    </div>
  )
}

type Verdict = 'confirm' | 'reject' | 'pin'
const REVIEWED: Record<Verdict, MsgKey> = { confirm: 'today.reviewed_confirm', reject: 'today.reviewed_reject', pin: 'today.reviewed_pin' }
/** 충돌은 하루 이만큼만 묻는다 */
const MAX_CONFLICTS = 2

/** 위 숫자와 아래 목록이 같이 쓰는 확인할 것 */
function toCheck(d: KnowledgePending) {
  const conflicts = d.conflicts.slice(0, MAX_CONFLICTS)
  return { conflicts, candidates: d.candidates, total: conflicts.length + d.candidates.length }
}

/** Check: 후보 지식 · 충돌 */
function CheckSection({ data, reload }: { data: KnowledgePending | undefined; reload: () => void }) {
  const t = useT()
  const review = async (id: string, verdict: Verdict) => {
    if ((await act('knowledge.review', { id, verdict })) !== undefined) {
      toast(t(REVIEWED[verdict]), { level: 'ok' })
      reload()
    }
  }
  const resolve = async (id: string, resolution: string) => {
    if ((await act('knowledge.resolve', { id, resolution })) !== undefined) {
      toast(t('today.resolved'), { level: 'ok' })
      reload()
    }
  }
  const { conflicts = [], candidates = [], total } = data ? toCheck(data) : {}
  return (
    <Section title={t('today.check')} count={total}>
      <div className="flex flex-col gap-2">
        {data && total === 0 ? (
          <Card className="p-1">
            <EmptyState compact title={t('today.check_empty')} />
          </Card>
        ) : null}
        {conflicts.map((c) => (
          <Card key={c.id} className="px-3 py-2.5">
            <div className="flex items-center gap-1.5 text-meta text-ink2">
              <Dot tone="danger" />
              {t('today.conflict')}
            </div>
            <div className="mt-1 text-sub font-medium text-ink">{c.title}</div>
            <div className="mt-2 grid grid-cols-2 gap-2">
              {(['a', 'b'] as const).map((side) => (
                <ChoiceTile key={side} value={c[side].value} caption={c[side].source} onClick={() => void resolve(c.id, side)} />
              ))}
            </div>
          </Card>
        ))}
        {candidates.map((k) => (
          <Card key={k.id} className="px-3 py-2.5">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5 text-meta text-ink2">
                  <Dot tone="warn" />
                  {t('today.candidate')} · {k.type}
                  {k.topic ? ` · ${k.topic}` : ''}
                </div>
                <div className="mt-1 text-sub font-medium text-ink">{k.title}</div>
                <div className="mt-0.5 line-clamp-2 text-meta text-ink2">{k.body}</div>
              </div>
              <div className="flex shrink-0 gap-0.5">
                <IconButton size="sm" label={t('today.confirm')} onClick={() => void review(k.id, 'confirm')}>
                  <Check />
                </IconButton>
                <IconButton size="sm" label={t('today.pin')} onClick={() => void review(k.id, 'pin')}>
                  <Pin />
                </IconButton>
                <IconButton size="sm" label={t('today.reject')} onClick={() => void review(k.id, 'reject')}>
                  <X />
                </IconButton>
              </div>
            </div>
          </Card>
        ))}
      </div>
    </Section>
  )
}

function ScrumSection({ initial }: { initial?: { morning: string | null; evening: string | null } }) {
  const t = useT()
  const [kind, setKind] = React.useState<'morning' | 'evening'>('morning')
  return (
    <Section
      title={t('today.scrum')}
      actions={
        <Segmented
          aria-label={t('today.scrum')}
          value={kind}
          onChange={setKind}
          options={[
            { value: 'morning', label: t('today.morning') },
            { value: 'evening', label: t('today.evening') },
          ]}
        />
      }
    >
      <ScrumEditor key={kind} kind={kind} initial={initial?.[kind]} empty={t('today.scrum_empty')} canRegen testId="today-scrum" />
    </Section>
  )
}
