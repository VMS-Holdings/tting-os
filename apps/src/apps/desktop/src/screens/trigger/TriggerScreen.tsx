// 자동화: 지켜보기 (WAIT · PAUSE · DONE) · 예약(예약 Run + 예약 프롬프트 작업, 여러 할 일에 한 번에 맡기기) · 주기 작업(시스템이 도는 간격)
import {
  AlertDialog,
  Badge,
  Button,
  Card,
  Dialog,
  DialogContent,
  Dot,
  EmptyState,
  ErrorLine,
  Field,
  IconButton,
  Input,
  ListRow,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  ScrollArea,
  Section,
  Select,
  SkeletonList,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  toast,
} from '@tting-task-manager/ui'
import { Eye, ListChecks, MoreHorizontal, Plus, RefreshCw } from 'lucide-react'
import * as React from 'react'
import { HEAD_LABEL_BUSY, Screen } from '../../parts/screen'
import type { Schedule, WatchWithTask } from '../../api-types'
import { ago, hhmm, useT } from '../../i18n'
import { useTargetRow } from '../../parts/target-row'
import { sourceName } from '../../parts/task'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { BulkDialog } from './bulk'
import { JobsSection } from './jobs'
import { LoopsSection } from './loops'
import { ScheduleDialog, ScheduleList, useSchedules } from './schedules'
import { isHttpUrl, urlAfterPick } from './watch-url'

/** 지켜보기를 붙일 할 일 고르기에 보이는 수 */
const TASK_CHOICES = 200
const URL_EXAMPLE = 'https://'

const STATES = ['wait', 'pause', 'done'] as const

export default function TriggerScreen({ route, active }: ScreenProps) {
  const t = useT()
  const tab = route.tab === 'scheduler' || route.tab === 'loops' ? route.tab : 'watch'
  const watches = useLatest('watch.list', {}, { active, scopes: ['watch'] })
  const schedules = useSchedules(active)
  useTargetRow(route.ref, !!(tab === 'watch' ? watches.data : schedules.data))
  const [adding, setAdding] = React.useState(false)
  const [editing, setEditing] = React.useState<Partial<Schedule> | null>(null)
  const [bulk, setBulk] = React.useState(false)
  return (
    <Tabs value={tab} onValueChange={(v) => go({ screen: 'trigger', tab: v })} className="flex h-full min-h-0 flex-col">
      <Screen
        title={t('trigger.title')}
        description={t('trigger.desc')}
        actions={
          tab === 'watch' ? (
            <Button aria-label={t('trigger.add_watch')} onClick={() => setAdding(true)}>
              <Plus />
              <span className={HEAD_LABEL_BUSY}>{t('trigger.add_watch')}</span>
            </Button>
          ) : tab === 'scheduler' ? (
            <>
              <Button variant="ghost" aria-label={t('batch.bulk')} onClick={() => setBulk(true)} data-testid="bulk-open">
                <ListChecks />
                <span className={HEAD_LABEL_BUSY}>{t('batch.bulk')}</span>
              </Button>
              <Button aria-label={t('trigger.new_schedule')} onClick={() => setEditing({})} data-testid="new-schedule">
                <Plus />
                <span className={HEAD_LABEL_BUSY}>{t('trigger.new_schedule')}</span>
              </Button>
            </>
          ) : undefined
        }
        lead={
          <TabsList className="border-b-0">
            <TabsTrigger value="watch" count={watches.data?.items.length}>
              {t('trigger.watches')}
            </TabsTrigger>
            <TabsTrigger value="scheduler" count={schedules.data?.items.length}>
              {t('trigger.scheduler')}
            </TabsTrigger>
            <TabsTrigger value="loops">{t('batch.loops')}</TabsTrigger>
          </TabsList>
        }
      >
      <ScrollArea className="flex-1">
        <div className="mx-auto max-w-page-wide px-screen-x py-5">
          <TabsContent value="watch">
            {watches.error ? <ErrorLine onRetry={watches.reload} retryLabel={t('common.retry')}>{watches.error}</ErrorLine> : null}
            {!watches.data ? (
              <SkeletonList />
            ) : !watches.data.items.length ? (
              <EmptyState icon={<Eye />} title={t('trigger.no_watches')} />
            ) : (
              <div className="flex flex-col gap-5">
                {STATES.map((s) => {
                  const list = watches.data!.items.filter((w) => w.state === s)
                  return (
                    <Section
                      key={s}
                      title={
                        <span className="inline-flex items-center gap-2">
                          <span>{t(`trigger.state_${s}`)}</span>
                          <span className="font-normal">{t(`trigger.state_desc_${s}`)}</span>
                        </span>
                      }
                      count={list.length}
                    >
                      {list.length ? (
                        <Card className="p-1">
                          {list.map((w) => (
                            <WatchRow key={w.id} w={w} picked={w.id === route.ref} reload={watches.reload} />
                          ))}
                        </Card>
                      ) : (
                        <p className="px-1 pb-1 text-meta text-ink2">{t('common.empty')}</p>
                      )}
                    </Section>
                  )
                })}
              </div>
            )}
          </TabsContent>
          <TabsContent value="scheduler" className="flex flex-col gap-6">
            <Section title={t('batch.schedules')} actions={<span className="text-meta text-ink2">{t('batch.schedules_hint')}</span>}>
              <ScheduleList q={schedules} active={active} picked={route.ref} onEdit={setEditing} />
            </Section>
            <JobsSection active={active && tab === 'scheduler'} picked={route.ref} />
          </TabsContent>
          <TabsContent value="loops">
            <LoopsSection />
          </TabsContent>
        </div>
      </ScrollArea>
      {adding ? <AddWatchDialog onClose={() => setAdding(false)} onAdded={watches.reload} /> : null}
      {bulk ? <BulkDialog onClose={() => setBulk(false)} /> : null}
      {editing ? <ScheduleDialog initial={editing} active={active} onClose={() => setEditing(null)} onSaved={schedules.reload} /> : null}
      </Screen>
    </Tabs>
  )
}

function scheduleLabel(s: string | null | undefined, t: ReturnType<typeof useT>): string | null {
  if (!s) return null
  if (s === 'hourly') return t('trigger.sched_hourly')
  const every = /^every[: ](\d+)m?$/.exec(s)
  if (every) return t('trigger.every_label', { n: Number(every[1]) })
  if (s.startsWith('daily@')) return t('trigger.sched_daily', { time: s.slice(6) })
  return s
}

function WatchRow({ w, picked, reload }: { w: WatchWithTask; picked: boolean; reload: () => void }) {
  const t = useT()
  const [del, setDel] = React.useState(false)
  const set = async (state: 'wait' | 'pause' | 'delete', done: Parameters<typeof t>[0]) => {
    if ((await act('watch.set', { ref: w.id, state })) !== undefined) {
      toast(t(done), { level: 'ok' })
      reload()
    }
  }
  const when =
    w.state === 'wait' && w.next_due
      ? t('trigger.next_due', { when: hhmm(w.next_due) })
      : t('trigger.last_checked', { when: w.last_checked ? ago(w.last_checked) : t('trigger.never') })
  return (
    <>
      <ListRow
        data-row={w.id}
        selected={picked}
        leading={<Dot tone={w.last_error ? 'danger' : w.state === 'wait' ? 'ink' : w.state === 'done' ? 'done' : 'idle'} pulse={w.state === 'wait' && !w.last_error} label={w.last_error ?? t(`trigger.state_${w.state}`)} />}
        title={
          <span className="flex items-center gap-2">
            <span className="truncate">{w.task?.title ?? w.task_id}</span>
            {w.auto ? null : <Badge tone="outline">{t('trigger.manual')}</Badge>}
          </span>
        }
        subtitle={
          w.last_error ? (
            <span className="inline-flex items-center gap-1.5">
              <Dot tone="danger" />
              {w.last_error}
            </span>
          ) : (
            [w.task?.ref, ...w.refs.map((r) => sourceName(r.kind)), scheduleLabel(w.schedule, t), when, w.last_changed ? t('trigger.last_changed', { when: ago(w.last_changed) }) : null].filter(Boolean).join(' · ')
          )
        }
        onClick={() => w.task && go(taskRoute(w.task.ref))}
        actions={
          <>
            {w.state !== 'done' ? (
              <IconButton
                label={t('trigger.check_now')}
                onClick={() =>
                  void act('watch.check_now', { id: w.id }).then((r) => {
                    if (r === undefined) return
                    toast('running' in r ? t('trigger.checking') : t('trigger.checked'), { level: 'ok' })
                    reload()
                  })
                }
              >
                <RefreshCw />
              </IconButton>
            ) : null}
            <Menu>
              <MenuTrigger asChild>
                <IconButton label={t('common.menu')} noTooltip>
                  <MoreHorizontal />
                </IconButton>
              </MenuTrigger>
              <MenuContent>
                {w.state === 'wait' ? <MenuItem onSelect={() => void set('pause', 'trigger.paused')}>{t('trigger.pause')}</MenuItem> : null}
                {w.state !== 'wait' ? <MenuItem onSelect={() => void set('wait', 'trigger.resumed')}>{t('trigger.resume')}</MenuItem> : null}
                <MenuSeparator />
                <MenuItem danger onSelect={() => setDel(true)}>
                  {t('trigger.remove')}
                </MenuItem>
              </MenuContent>
            </Menu>
          </>
        }
      />
      <AlertDialog
        open={del}
        onOpenChange={setDel}
        title={t('trigger.remove')}
        description={w.task?.title ?? w.id}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void set('delete', 'trigger.removed')}
      />
    </>
  )
}

function AddWatchDialog({ onClose, onAdded }: { onClose: () => void; onAdded: () => void }) {
  const t = useT()
  const open = useLatest('app.tasks', { status: 'open', limit: TASK_CHOICES })
  const [ref, setRef] = React.useState('')
  const [url, setUrl] = React.useState('')
  // 앞서 자동으로 채운 주소. 사람이 고쳐 적었는지 가린다
  const filled = React.useRef('')
  const valid = !!ref && isHttpUrl(url)
  const pick = (next: string) => {
    setRef(next)
    const source = open.data?.items.find((i) => i.ref === next)?.url
    const after = urlAfterPick(url, filled.current, source)
    filled.current = after.filled
    setUrl(after.url)
  }
  const add = async () => {
    const r = await act('watch.add', { ref, url: url.trim() })
    if (r !== undefined) {
      toast(t('trigger.added'), { level: 'ok' })
      onAdded()
      onClose()
    }
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('trigger.add_watch')}
        description={t('trigger.add_watch_desc')}
        width="sm"
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid} onClick={() => void add()}>
              {t('common.add')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('trigger.task_pick')} hint={t('trigger.task_pick_hint')}>
            <Select
              aria-label={t('trigger.task_pick')}
              value={ref || undefined}
              onValueChange={pick}
              placeholder={t('trigger.task_pick')}
              options={(open.data?.items ?? []).map((i) => ({ value: i.ref, label: i.title ?? i.ref }))}
            />
          </Field>
          <Field label={t('trigger.url')} htmlFor="w-url">
            <Input id="w-url" value={url} onChange={(e) => setUrl(e.target.value)} placeholder={URL_EXAMPLE} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}
