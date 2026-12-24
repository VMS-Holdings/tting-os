// 할 일 제목: 눌러서 그 자리에서 고친다. Enter 나 「저장」으로 저장하고, Esc 나 「취소」로 되돌린다. 칸을 벗어나면 쓰던 채로 둔다
import { cn, ErrorLine } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Item } from '../../api-types'
import { useT } from '../../i18n'
import { taskTitle, useDraft } from './task-desc'
import { DraftActions, SETTLE_MS, usePressing } from './TaskDescription'

const BOX = '-mx-2 -my-0.5 rounded-md border px-2 py-0.5 font-semibold text-ink'

export function TaskTitle({ item, compact, onSaved }: { item: Item; compact?: boolean; onSaved: (item: Item) => void }) {
  const t = useT()
  const id = item.ref
  const title = item.title ?? ''
  const draft = useDraft(taskTitle, id)
  const writing = !!draft
  const input = React.useRef<HTMLTextAreaElement>(null)
  const read = React.useRef<HTMLButtonElement>(null)
  /** 이 칸에서 눌러 열었다. 같은 할 일이 다른 화면에도 떠 있을 수 있다 */
  const mine = React.useRef(false)
  /** 글쇠로 닫았다: 초점을 제목에 돌려준다 */
  const byKey = React.useRef(false)
  const size = compact ? 'text-sub' : 'text-body'

  React.useLayoutEffect(() => {
    if (writing && mine.current) input.current?.select()
    if (!writing && byKey.current) read.current?.focus({ preventScroll: true })
    byKey.current = false
    if (!writing) mine.current = false
  }, [writing])
  // 글이 길면 줄이 늘어난다
  React.useLayoutEffect(() => {
    const el = input.current
    if (!el) return
    el.style.height = 'auto'
    el.style.height = `${el.scrollHeight + 2}px`
  }, [draft?.text])
  const pressing = usePressing(writing)
  const leaving = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  const leave = () => {
    if (input.current && input.current === document.activeElement) return
    if (pressing.current) return void (leaving.current = setTimeout(leave, SETTLE_MS))
    taskTitle.leave(id)
  }
  React.useEffect(
    () => () => {
      clearTimeout(leaving.current)
      if (mine.current) taskTitle.leave(id)
    },
    [id],
  )

  if (!draft)
    return (
      <h1 className="min-w-0 flex-1">
        <button
          ref={read}
          type="button"
          title={title}
          data-testid="task-title"
          className={cn(BOX, size, 'w-[calc(100%+1rem)] cursor-text border-transparent text-left transition-colors hover:border-line')}
          onClick={() => {
            if (!document.getSelection()?.isCollapsed) return
            mine.current = true
            taskTitle.begin(id, title)
          }}
        >
          <span className={compact ? 'line-clamp-2' : undefined}>{title}</span>
        </button>
      </h1>
    )

  return (
    <div className="flex min-w-0 flex-1 flex-col gap-1">
      <div className="flex flex-wrap items-start justify-end gap-x-3 gap-y-1">
        <textarea
          ref={input}
          rows={1}
          aria-label={t('chat.field_title')}
          value={draft.text}
          // 제목은 한 줄이다: 붙여 넣은 줄바꿈은 빈칸으로
          onChange={(e) => taskTitle.change(id, e.target.value.replace(/\s*\n\s*/g, ' '))}
          onKeyDown={(e) => {
            // 조합 중인 Enter · Esc 는 글자를 정하는 것이다
            if (e.nativeEvent.isComposing || e.keyCode === 229 || (e.key !== 'Enter' && e.key !== 'Escape')) return
            e.preventDefault()
            e.stopPropagation()
            byKey.current = true
            if (e.key === 'Escape') taskTitle.cancel(id)
            else if (draft.text.trim()) void taskTitle.save(id).then((made) => made && onSaved(made))
          }}
          onBlur={() => {
            clearTimeout(leaving.current)
            leaving.current = setTimeout(leave, SETTLE_MS)
          }}
          className={cn(BOX, size, 'min-w-40 flex-1 resize-none overflow-hidden border-input bg-panel outline-none focus-visible:border-ring')}
        />
        <DraftActions store={taskTitle} id={id} onSaved={onSaved} required saveKey="Enter" />
      </div>
      {draft.error ? <ErrorLine className="text-meta">{t('common.error', { message: draft.error })}</ErrorLine> : null}
    </div>
  )
}
