// 할 일 설명: 읽던 자리에서 눌러 마크다운으로 고친다. 「저장」이나 ⌘Enter 로만 저장하고, 「취소」나 Esc 로 되돌린다. 칸을 벗어나면 쓰던 채로 둔다. 스크롤과 최대 높이는 둘러싼 칸(TaskHead)이 맡는다
import { Button, type Caret, caretAt, cn, ErrorLine, Markdown, MarkdownArea, type RichInputHandle } from '@tting-task-manager/ui'
import { Check, X } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Item } from '../../api-types'
import { useT } from '../../i18n'
import { keyText } from '../../shell/hotkey'
import { taskDesc, useDescDraft } from './task-desc'

/** 초점이 떠난 뒤 기다리는 시간 (ms). 편집기는 조합하던 마지막 글자를 초점이 떠난 뒤에 넘긴다 */
const SETTLE_MS = 50

const BOX = '-mx-2 rounded-md border px-2 py-1.5'

type Saved = (item: Item) => void

const saveDesc = (ref: string, onSaved: Saved) => void taskDesc.save(ref).then((made) => made && onSaved(made))

/** 쓰는 동안의 「저장」 · 「취소」. 스크롤해도 남는 탭 줄에 둔다 */
export function DescActions({ task, onSaved }: { task: string; onSaved: Saved }) {
  const t = useT()
  const saving = !!useDescDraft(task)?.saving
  return (
    <div className="flex shrink-0 items-center gap-1">
      <Button size="sm" variant="ghost" disabled={saving} title={`${t('common.cancel')} (Esc)`} onClick={() => taskDesc.cancel(task)}>
        <X />
        <span className="@max-md:sr-only">{t('common.cancel')}</span>
      </Button>
      <Button size="sm" variant="primary" disabled={saving} title={`${t('common.save')} (${keyText('⌘↵')})`} onClick={() => setTimeout(() => saveDesc(task, onSaved), SETTLE_MS)}>
        <Check />
        <span className="@max-md:sr-only">{t('common.save')}</span>
      </Button>
    </div>
  )
}

export function TaskDescription({ item, onSaved }: { item: Item; onSaved: Saved }) {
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
  /** 다른 곳을 눌러 닫힌다: 초점을 다시 가져오지 않는다 */
  const left = React.useRef(false)
  const pressing = React.useRef(false)
  const leaving = React.useRef<ReturnType<typeof setTimeout>>(undefined)

  const begin = (at: Caret | null) => {
    mine.current = true
    caret.current = at
    taskDesc.begin(ref, body)
  }
  const leave = () => {
    if (box.current?.contains(document.activeElement)) return
    // 단추를 누르고 있는 동안 칸이 닫히면 단추가 움직여 누름이 빗나간다
    if (pressing.current) return void (leaving.current = setTimeout(leave, SETTLE_MS))
    left.current = true
    taskDesc.leave(ref)
  }

  React.useLayoutEffect(() => {
    if (writing) {
      left.current = false
      if (mine.current) input.current?.focus(caret.current)
      const press = (e: PointerEvent) => void (pressing.current = e.type === 'pointerdown')
      const on = ['pointerdown', 'pointerup', 'pointercancel'] as const
      on.forEach((k) => window.addEventListener(k, press, true))
      return () => {
        on.forEach((k) => window.removeEventListener(k, press, true))
        pressing.current = false
      }
    }
    if (mine.current && !left.current && (!document.activeElement || document.activeElement === document.body)) box.current?.focus({ preventScroll: true })
    mine.current = false
  }, [writing])
  // 방을 옮기거나 다른 탭을 골라 칸이 사라져도 고친 글은 남는다
  React.useEffect(
    () => () => {
      clearTimeout(leaving.current)
      if (mine.current) taskDesc.leave(ref)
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
        }}
        onBlur={() => {
          clearTimeout(leaving.current)
          leaving.current = setTimeout(leave, SETTLE_MS)
        }}
      >
        <MarkdownArea
          ref={input}
          label={t('chat.field_body')}
          placeholder={t('chat.desc_empty')}
          value={draft.text}
          onChange={(text) => taskDesc.change(ref, text)}
          onSubmit={() => saveDesc(ref, onSaved)}
          onEscape={() => taskDesc.cancel(ref)}
          className={cn(BOX, 'min-h-full w-auto overflow-visible')}
        />
        {draft.error ? (
          <ErrorLine className="mt-1.5 text-meta" onRetry={() => saveDesc(ref, onSaved)} retryLabel={t('common.retry')}>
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
