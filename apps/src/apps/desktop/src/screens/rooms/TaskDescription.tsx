// 읽던 자리에서 눌러 마크다운으로 고친다. 「저장」이나 ⌘Enter 로만 저장하고, 「취소」나 Esc 로 되돌린다. 칸을 벗어나면 쓰던 채로 둔다. 할 일 설명과 Run 의 목표가 쓴다
import { Button, type Caret, caretAt, cn, ErrorLine, Markdown, MarkdownArea, type RichInputHandle } from '@tting-task-manager/ui'
import { Check, X } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Item } from '../../api-types'
import { useT } from '../../i18n'
import { keyText } from '../../shell/hotkey'
import { type DraftStore, taskDesc, useDraft } from './task-desc'

/** 초점이 떠난 뒤 기다리는 시간 (ms). 편집기는 조합하던 마지막 글자를 초점이 떠난 뒤에 넘긴다 */
export const SETTLE_MS = 50

const BOX = '-mx-2 rounded-md border px-2 py-1.5'

const saveDraft = <T,>(store: DraftStore<T>, id: string, onSaved: (made: T) => void) => void store.save(id).then((made) => made && onSaved(made))

/** 쓰는 동안 어딘가를 누르고 있는지. 단추를 누르고 있는 동안 칸이 닫히면 단추가 움직여 누름이 빗나간다 */
export function usePressing(on: boolean) {
  const pressing = React.useRef(false)
  React.useLayoutEffect(() => {
    if (!on) return
    const press = (e: PointerEvent) => void (pressing.current = e.type === 'pointerdown')
    const kinds = ['pointerdown', 'pointerup', 'pointercancel'] as const
    kinds.forEach((k) => window.addEventListener(k, press, true))
    return () => {
      kinds.forEach((k) => window.removeEventListener(k, press, true))
      pressing.current = false
    }
  }, [on])
  return pressing
}

/** 쓰는 동안의 「저장」 · 「취소」 */
export function DraftActions<T>({ store, id, onSaved, required, saveKey = keyText('⌘↵') }: { store: DraftStore<T>; id: string; onSaved: (made: T) => void; required?: boolean; saveKey?: string }) {
  const t = useT()
  const draft = useDraft(store, id)
  const saving = !!draft?.saving
  return (
    <div className="flex shrink-0 items-center gap-1">
      <Button size="sm" variant="ghost" disabled={saving} title={`${t('common.cancel')} (Esc)`} onClick={() => store.cancel(id)}>
        <X />
        <span className="@max-md:sr-only">{t('common.cancel')}</span>
      </Button>
      <Button size="sm" variant="primary" disabled={saving || (required && !draft?.text.trim())} title={`${t('common.save')} (${saveKey})`} onClick={() => setTimeout(() => saveDraft(store, id, onSaved), SETTLE_MS)}>
        <Check />
        <span className="@max-md:sr-only">{t('common.save')}</span>
      </Button>
    </div>
  )
}

/** 할 일 설명. 스크롤과 최대 높이는 둘러싼 칸(TaskHead)이 맡는다 */
export function TaskDescription({ item, onSaved }: { item: Item; onSaved: (item: Item) => void }) {
  const t = useT()
  return <InlineMarkdown store={taskDesc} id={item.ref} text={item.body ?? ''} label={t('chat.field_body')} placeholder={t('chat.desc_empty')} onSaved={onSaved} data-testid="task-desc" />
}

export function InlineMarkdown<T>({
  store,
  id,
  text: body,
  label,
  placeholder,
  required,
  lines,
  onSaved,
  className,
  readClassName,
  'data-testid': testId,
}: {
  store: DraftStore<T>
  id: string
  text: string
  label: string
  placeholder: string
  /** 빈 글은 저장하지 않는다 */
  required?: boolean
  /** 읽을 때는 두 줄까지 보인다 */
  lines?: boolean
  onSaved: (made: T) => void
  className?: string
  readClassName?: string
  'data-testid'?: string
}) {
  const t = useT()
  const draft = useDraft(store, id)
  const writing = !!draft
  const box = React.useRef<HTMLDivElement>(null)
  const input = React.useRef<RichInputHandle>(null)
  /** 이 칸에서 쓰고 있다. 같은 할 일이 다른 화면(작업 현황)에도 떠 있을 수 있다 */
  const mine = React.useRef(false)
  const caret = React.useRef<Caret | null>(null)
  /** 다른 곳을 눌러 닫힌다: 초점을 다시 가져오지 않는다 */
  const left = React.useRef(false)
  const pressing = usePressing(writing)
  const leaving = React.useRef<ReturnType<typeof setTimeout>>(undefined)

  const save = () => {
    if (!required || store.get(id)?.text.trim()) saveDraft(store, id, onSaved)
  }
  const begin = (at: Caret | null) => {
    mine.current = true
    caret.current = at
    store.begin(id, body)
  }
  const leave = () => {
    if (box.current?.contains(document.activeElement)) return
    if (pressing.current) return void (leaving.current = setTimeout(leave, SETTLE_MS))
    left.current = true
    store.leave(id)
  }

  React.useLayoutEffect(() => {
    if (writing) {
      left.current = false
      if (mine.current) input.current?.focus(caret.current)
      return
    }
    if (mine.current && !left.current && (!document.activeElement || document.activeElement === document.body)) box.current?.focus({ preventScroll: true })
    mine.current = false
  }, [writing])
  // 방을 옮기거나 다른 탭을 골라 칸이 사라져도 고친 글은 남는다
  React.useEffect(
    () => () => {
      clearTimeout(leaving.current)
      if (mine.current) store.leave(id)
    },
    [store, id],
  )

  if (draft)
    return (
      <div
        ref={box}
        className={cn('grid min-h-24 flex-1 grid-rows-[1fr_auto]', className)}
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
          label={label}
          placeholder={placeholder}
          value={draft.text}
          onChange={(text) => store.change(id, text)}
          onSubmit={save}
          onEscape={() => store.cancel(id)}
          className={cn(BOX, 'min-h-full w-auto overflow-visible')}
        />
        {draft.error ? (
          <ErrorLine className="mt-1.5 text-meta" onRetry={save} retryLabel={t('common.retry')}>
            {t('common.error', { message: draft.error })}
          </ErrorLine>
        ) : null}
      </div>
    )

  return (
    <div
      ref={box}
      role={body ? 'group' : 'button'}
      aria-label={body ? label : undefined}
      tabIndex={0}
      data-testid={testId}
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
      className={cn(BOX, 'min-h-9 flex-1 cursor-text border-transparent transition-colors hover:border-line focus-visible:-outline-offset-2', readClassName)}
    >
      {body && lines ? (
        <p className="line-clamp-2 text-sub whitespace-pre-wrap text-ink2">{body}</p>
      ) : body ? (
        <Markdown compact htmlAsText className="[&_p]:whitespace-pre-wrap" onLink={(h) => void openUrl(h)}>
          {body}
        </Markdown>
      ) : (
        <span className="text-sub text-ink2">{placeholder}</span>
      )}
    </div>
  )
}
