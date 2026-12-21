// 대화 기록 안의 결과물 카드 · 보낸 코멘트 묶음, 칸 아래 입력의 코멘트 칩
import { Button, IconButton, type PaneDragProps } from '@tting-task-manager/ui'
import { MessageSquare, X } from 'lucide-react'
import * as React from 'react'
import type { Preview, PreviewComment, SentComment } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { unsentOf, sizeLabel } from './outputs'

export const kindLabel = (k: Preview['kind']) => `chat.output_kind_${k}` as const

/** 카드를 끌어 칸에 놓으면 거기에 열린다 */
type CardDrag = PaneDragProps

export const OutputCard = ({ preview, ...p }: { preview: Preview; icon: React.ReactNode; onOpen: () => void; drag?: CardDrag }) => <MadeCard file={preview} {...p} />

export function MadeCard({ file, icon, onOpen, drag }: { file: Pick<Preview, 'name' | 'kind' | 'size'>; icon: React.ReactNode; onOpen: () => void; drag?: CardDrag }) {
  const t = useT()
  return (
    <div data-testid="output-card" className="mt-2 flex max-w-md items-center gap-2.5 rounded-lg border border-line bg-panel py-2 pr-2 pl-2.5" {...drag}>
      <span className="inline-grid size-8 shrink-0 place-items-center rounded-md bg-muted text-ink2 [&_svg]:size-4">{icon}</span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-sub font-medium text-ink">{file.name}</div>
        <div className="truncate text-min text-ink2">
          {[t(kindLabel(file.kind)), sizeLabel(file.size)].filter(Boolean).join(' · ')}
        </div>
      </div>
      <Button size="sm" onClick={onOpen}>
        {t('chat.output_preview')}
      </Button>
    </div>
  )
}

/** 사용자가 보낸 코멘트 묶음 (메시지 meta.comments) */
export function SentComments({ items }: { items: SentComment[] }) {
  const t = useT()
  return (
    <div data-testid="sent-comments" className="flex flex-col gap-0.5 rounded-md border border-line bg-panel px-2.5 py-2 text-meta">
      <div className="text-min font-semibold text-ink2">{t('chat.comments_bundle', { n: items.length })}</div>
      {items.map((c) => (
        <div key={c.n} className="flex min-w-0 items-baseline gap-2">
          <span className="shrink-0 font-mono font-semibold text-ink">c{c.n}</span>
          <span className="max-w-[40%] shrink-0 truncate font-mono text-min text-ink2">
            {c.file} {c.target}
          </span>
          <span className="min-w-0 text-ink">{c.body}</span>
        </div>
      ))}
    </div>
  )
}

/** 할 일의 보내기 전 코멘트: 칩을 누르면 붙고, 붙은 것은 하나씩 뺄 수 있다 */
export function useCommentChip(task: string | undefined, active: boolean) {
  const got = useLatest('preview.comments', { task: task ?? '' }, { active, skip: !task, scopes: ['previews'] })
  const unsent = React.useMemo(() => unsentOf(got.data?.items ?? []), [got.data])
  const [on, setOn] = React.useState(false)
  const [left, setLeft] = React.useState<Set<string>>(new Set())
  const picked = on ? unsent.filter((c) => !left.has(c.id)) : []
  React.useEffect(() => {
    if (!unsent.length) setOn(false)
  }, [unsent.length])
  return {
    unsent,
    picked,
    on,
    toggle: () => (setOn(!on), setLeft(new Set())),
    drop: (id: string) => setLeft(new Set([...left, id])),
    clear: () => (setOn(false), setLeft(new Set()), got.reload()),
  }
}

export function CommentChip({ chip }: { chip: ReturnType<typeof useCommentChip> }) {
  const t = useT()
  if (!chip.unsent.length) return null
  return (
    <div className="flex flex-col gap-1.5 px-1.5 pt-1" data-testid="comment-chip">
      <button
        type="button"
        aria-pressed={chip.on}
        onClick={chip.toggle}
        className={
          chip.on
            ? 'inline-flex h-6 cursor-default items-center gap-1.5 self-start rounded-md border border-accent bg-accent-soft px-2 text-meta text-ink [&_svg]:size-3.5'
            : 'inline-flex h-6 cursor-default items-center gap-1.5 self-start rounded-md border border-dashed border-input px-2 text-meta text-ink2 hover:text-ink [&_svg]:size-3.5'
        }
      >
        <MessageSquare />
        {chip.on ? t('chat.comment_chip_on', { n: chip.picked.length }) : t('chat.comment_chip', { n: chip.unsent.length })}
        {chip.on ? <X aria-label={t('chat.comment_chip_off')} /> : null}
      </button>
      {chip.on && chip.picked.length ? (
        <div className="flex max-h-32 flex-col gap-px overflow-y-auto rounded-md border border-line bg-bg p-1">
          {chip.picked.map((c: PreviewComment) => (
            <div key={c.id} className="flex min-w-0 items-center gap-2 rounded-sm px-1.5 py-0.5 text-meta hover:bg-hover">
              <span className="shrink-0 font-mono font-semibold text-ink">c{c.n}</span>
              <span className="min-w-0 flex-1 truncate text-ink">{c.body}</span>
              <IconButton size="sm" label={t('chat.comment_chip_drop', { n: c.n })} onClick={() => chip.drop(c.id)}>
                <X />
              </IconButton>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
}
