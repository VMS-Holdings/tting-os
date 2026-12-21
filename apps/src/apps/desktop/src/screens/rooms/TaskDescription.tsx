// 할 일 설명: 읽던 자리에서 눌러 마크다운으로 고친다. 칸을 벗어나거나 ⌘Enter 면 저장, Esc 면 취소다. 스크롤과 최대 높이는 둘러싼 칸(TaskHead)이 맡는다
import { type Caret, caretAt, cn, ErrorLine, Markdown, MarkdownArea, type RichInputHandle } from '@tting-task-manager/ui'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Item } from '../../api-types'
import { useT } from '../../i18n'
import { taskDesc, useDescDraft } from './task-desc'

/** 칸을 벗어난 뒤 저장하기까지 (ms). 편집기는 조합하던 마지막 글자를 초점이 떠난 뒤에 넘긴다 */
const SETTLE_MS = 50

const BOX = '-mx-2 rounded-md border px-2 py-1.5'

export function TaskDescription({ item, onSaved }: { item: Item; onSaved: (item: Item) => void }) {
  const t = useT()
  const { ref } = item
  const body = item.body ?? ''
  const draft = useDescDraft(ref)
  const writing = !!draft
  const box = React.useRef<HTMLDivElement>(null)
  const input = React.useRef<RichInputHandle>(null)
  /** 이 칸에서 쓰고 있다. 같은 할 일이 다른 화면(작업 현황)에도 떠 있을 수 있다 */
  const mine = React.useRef(false)
  const caret = React.useRef<Caret | null>(null)
  /** 자판으로 끝냈다: 초점을 읽는 칸으로 돌려준다 */
  const back = React.useRef(false)
  const leaving = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  const saved = React.useRef(onSaved)
  saved.current = onSaved

  const save = (stay?: boolean) => void taskDesc.save(ref, stay).then((made) => made && saved.current(made))
  const begin = (at: Caret | null) => {
    mine.current = true
    caret.current = at
    taskDesc.begin(ref, body)
  }

  React.useLayoutEffect(() => {
    if (writing) {
      if (mine.current) input.current?.focus(caret.current)
      return
    }
    mine.current = false
    if (back.current && (!document.activeElement || document.activeElement === document.body)) box.current?.focus({ preventScroll: true })
    back.current = false
  }, [writing])
  // 방을 옮기거나 다른 탭을 골라 칸이 사라져도 저장한다
  React.useEffect(
    () => () => {
      clearTimeout(leaving.current)
      if (mine.current) save()
    },
    [ref],
  )

  if (draft)
    return (
      <div
        ref={box}
        className="grid min-h-24 flex-1 grid-rows-[1fr_auto]"
        onFocus={() => {
          clearTimeout(leaving.current)
          mine.current = true
          taskDesc.hold(ref)
        }}
        onBlur={() => {
          clearTimeout(leaving.current)
          leaving.current = setTimeout(() => {
            if (!box.current?.contains(document.activeElement)) save()
            // 다른 앱으로 갔다: 저장하되 쓰던 칸은 열어 둔다
            else if (!document.hasFocus()) save(true)
          }, SETTLE_MS)
        }}
      >
        <MarkdownArea
          ref={input}
          label={t('chat.field_body')}
          placeholder={t('chat.desc_empty')}
          value={draft.text}
          onChange={(text) => taskDesc.change(ref, text)}
          onSubmit={() => {
            back.current = true
            save()
          }}
          onEscape={() => {
            back.current = true
            taskDesc.cancel(ref)
          }}
          className={cn(BOX, 'min-h-full w-auto overflow-visible')}
        />
        {draft.error ? (
          <ErrorLine className="mt-1.5 text-meta" onRetry={() => save()} retryLabel={t('common.retry')}>
            {t('common.error', { message: draft.error })}
          </ErrorLine>
        ) : null}
      </div>
    )

  return (
    <div
      ref={box}
      role={body ? 'group' : 'button'}
      aria-label={body ? t('chat.field_body') : undefined}
      tabIndex={0}
      data-testid="task-desc"
      onClick={(e) => {
        // 링크는 링크로, 끌어 고른 글은 고른 채로 둔다
        if ((e.target as HTMLElement).closest('a') || !document.getSelection()?.isCollapsed) return
        begin(caretAt(e.currentTarget, e.clientX, e.clientY))
      }}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget || (e.key !== 'Enter' && (body || e.key !== ' '))) return
        e.preventDefault()
        begin(null)
      }}
      className={cn(BOX, 'min-h-9 flex-1 cursor-text border-transparent transition-colors hover:border-line focus-visible:-outline-offset-2')}
    >
      {body ? (
        <Markdown compact htmlAsText className="[&_p]:whitespace-pre-wrap" onLink={(h) => void openUrl(h)}>
          {body}
        </Markdown>
      ) : (
        <span className="text-sub text-ink2">{t('chat.desc_empty')}</span>
      )}
    </div>
  )
}
