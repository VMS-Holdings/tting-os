// 할 일 화면 밖에서 「할 일 합치기」를 누르면 뜨는 창: 할 일을 찾아 둘 이상 고르고 남길 것을 정해 합친다.
import { Button, Checkbox, Dialog, DialogContent, ErrorLine, Input, Select, SkeletonList, cn } from '@tting-os/ui'
import { Search } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { shellMerge, useMerge } from '../parts/merge'
import { StatusIcon, statusLabel } from '../parts/task'
import { matchTasks, projectOf, visibleTasks } from '../screens/tasks/filter'
import { useLatest } from './data'

export function MergeDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? <Picker close={() => onOpenChange(false)} /> : null}
    </Dialog>
  )
}

function Picker({ close }: { close: () => void }) {
  const t = useT()
  const tasks = useLatest('app.tasks', {}, { scopes: ['tasks'] })
  const m = useMerge()
  const [q, setQ] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const all = React.useMemo(() => visibleTasks(tasks.data?.items ?? []), [tasks.data])
  const shown = matchTasks(all, { q })
  const chosen = all.filter((i) => m.picked.includes(i.ref))
  const ready = !!m.keep && chosen.length >= 2

  const run = async () => {
    if (!ready || busy) return
    setBusy(true)
    const r = await shellMerge(m.keep!, m.picked.filter((x) => x !== m.keep))
    setBusy(false)
    if (r) close()
  }

  return (
    <DialogContent
      title={t('shell.merge_tasks')}
      description={t(chosen.length < 2 ? 'tasks.merge_dialog_hint' : 'tasks.merge_keep_hint')}
      closeLabel={t('common.close')}
      data-testid="merge-dialog"
      footer={
        <>
          <span data-testid="merge-picked" className="mr-auto shrink-0 self-center text-meta whitespace-nowrap tabular-nums text-ink2">
            {t('tasks.merge_picked', { n: chosen.length })}
          </span>
          {chosen.length >= 2 ? (
            <Select
              aria-label={t('tasks.merge_keep')}
              value={m.keep ?? undefined}
              onValueChange={m.setKeep}
              className="min-w-0 flex-1"
              options={chosen.map((i) => ({ value: i.ref, label: `${t('tasks.merge_keep')}: ${i.title ?? i.ref}` }))}
            />
          ) : null}
          <Button variant="ghost" onClick={close}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" disabled={!ready || busy} onClick={() => void run()} data-testid="merge-run">
            {t('tasks.merge_run')}
          </Button>
        </>
      }
    >
      <Input autoFocus icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('tasks.search_placeholder')} aria-label={t('tasks.search_placeholder')} data-testid="merge-search" />
      <div className="mt-2 h-scroll overflow-y-auto">
        {tasks.error ? (
          <ErrorLine className="px-3 py-2" onRetry={tasks.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {tasks.error}
          </ErrorLine>
        ) : !tasks.data ? (
          <SkeletonList rows={5} />
        ) : shown.length === 0 ? (
          <div className="px-3 py-6 text-center text-sub text-ink2">{t(all.length ? 'tasks.empty' : 'tasks.none')}</div>
        ) : (
          shown.map((i) => {
            const on = m.picked.includes(i.ref)
            const project = projectOf(i)
            return (
              <label key={i.ref} data-merge-row={i.ref} className={cn('flex min-h-10 cursor-default items-center gap-3 rounded-md px-3 py-2 hover:bg-hover', on && 'bg-selected')}>
                <Checkbox checked={on} onCheckedChange={() => m.toggle(i.ref)} aria-label={i.title ?? i.ref} />
                <StatusIcon status={i.status} />
                <span className="min-w-0 flex-1 truncate text-sub text-ink">{i.title ?? t('tasks.untitled')}</span>
                <span className="shrink-0 text-meta text-ink2">{[statusLabel(i.status ?? 'todo'), project].filter(Boolean).join(' · ')}</span>
              </label>
            )
          })
        )}
      </div>
    </DialogContent>
  )
}
