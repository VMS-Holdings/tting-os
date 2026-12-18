// 마크다운 입력칸 (TipTap): `# ` 제목 · `- ` 목록 · `**굵게**` 가 쓰는 자리에서 바로 서식으로 보이고, 값은 마크다운 글이다.
import { Extension } from '@tiptap/core'
import { Placeholder } from '@tiptap/extensions'
import { Markdown } from '@tiptap/markdown'
import { Slice } from '@tiptap/pm/model'
import { Plugin } from '@tiptap/pm/state'
import { EditorContent, useEditor } from '@tiptap/react'
import StarterKit from '@tiptap/starter-kit'
import { Marked, type marked } from 'marked'
import * as React from 'react'
import { cn } from '../lib/cn'

export interface RichInputHandle {
  focus: () => void
  blur: () => void
}

interface Handlers {
  onEnter?: (mod: boolean) => void
  enterBreaks?: boolean
  onEscape?: () => boolean | void
  onPaste?: (data: DataTransfer) => boolean
}

// AI 에게 보내는 글이라 친 글자 그대로 둔다: `<b>` · URL 은 글자로 읽고, `<` · `&` · `_` 를 `&lt;` · `\_` 로 바꾸지 않는다.
const literalMarked = () => new Marked({ gfm: true, tokenizer: { html: () => undefined, tag: () => undefined, url: () => undefined, autolink: () => undefined } })

const LiteralMarkdown = Markdown.extend({
  onBeforeCreate(event) {
    this.parent?.(event)
    // 3.35.2 의 비공개 메서드. 바뀌면 rich-input.test.ts 가 깨진다
    ;(this.editor.markdown as unknown as { encodeTextForMarkdown: (t: string) => string }).encodeTextForMarkdown = (t) => t
  },
})

const ComposerKeys = Extension.create<{ handlers: () => Handlers }>({
  name: 'composerKeys',
  priority: 1000,
  addKeyboardShortcuts() {
    const h = this.options.handlers
    return {
      Enter: () => {
        const { onEnter, enterBreaks } = h()
        if (!onEnter || enterBreaks) return false
        onEnter(false)
        return true
      },
      'Mod-Enter': () => {
        const { onEnter } = h()
        if (!onEnter) return false
        onEnter(true)
        return true
      },
      'Shift-Enter': ({ editor }) =>
        editor.commands.first(({ commands }) => [
          () => commands.newlineInCode(),
          () => commands.splitListItem('listItem'),
          () => commands.createParagraphNear(),
          () => commands.liftEmptyBlock(),
          () => commands.splitBlock(),
        ]),
    }
  },
  addProseMirrorPlugins() {
    const editor = this.editor
    const h = this.options.handlers
    return [
      new Plugin({
        props: {
          handleKeyDown: (_view, event) => {
            if (event.key !== 'Escape' || !h().onEscape?.()) return false
            // 입력이 Esc 를 썼으면 (불러낸 입력 닫기) 화면의 Esc 는 하지 않는다
            event.stopPropagation()
            return true
          },
          handlePaste: (view, event) => {
            const data = event.clipboardData
            if (!data) return false
            if (h().onPaste?.(data)) return true
            const text = data.getData('text/plain')
            if (!text) return false
            if (view.state.selection.$from.parent.type.spec.code) {
              view.dispatch(view.state.tr.insertText(text).scrollIntoView())
              return true
            }
            const doc = editor.schema.nodeFromJSON(editor.markdown!.parse(text))
            view.dispatch(view.state.tr.replaceSelection(Slice.maxOpen(doc.content)).scrollIntoView())
            return true
          },
          // 파일은 입력을 둘러싼 칸이 받는다 (편집기에 넣지 않는다)
          handleDrop: (_view, event) => !!event.dataTransfer?.files.length,
        },
      }),
    ]
  },
})

export const markdownExtensions = () => [
  StarterKit.configure({ underline: false, link: { openOnClick: false, autolink: false, linkOnPaste: false } }),
  LiteralMarkdown.configure({ marked: literalMarked() as unknown as typeof marked }),
]

const markdownOf = (md: string) => md.replace(/\s+$/, '')

const LOOK = [
  'block outline-none whitespace-pre-wrap [overflow-wrap:anywhere]',
  '[&_.is-editor-empty:first-child]:before:pointer-events-none [&_.is-editor-empty:first-child]:before:float-left [&_.is-editor-empty:first-child]:before:h-0 [&_.is-editor-empty:first-child]:before:text-ink2 [&_.is-editor-empty:first-child]:before:content-[attr(data-placeholder)]',
  '[&>*+*]:mt-1 [&>p+p]:mt-0',
  '[&_h1]:text-title [&_h1]:font-semibold [&_h2]:text-heading [&_h2]:font-semibold [&_h3]:text-body [&_h3]:font-semibold [&_h4]:font-semibold [&_h5]:font-semibold [&_h6]:font-semibold',
  '[&_ul]:list-disc [&_ul]:pl-5 [&_ol]:list-decimal [&_ol]:pl-5 [&_li]:marker:text-ink2',
  '[&_strong]:font-semibold [&_a]:underline [&_a]:decoration-accent [&_a]:underline-offset-4',
  '[&_blockquote]:border-l-2 [&_blockquote]:border-accent [&_blockquote]:pl-3 [&_blockquote]:text-ink2',
  '[&_code]:rounded-[4px] [&_code]:bg-hover [&_code]:px-1 [&_code]:py-0.5 [&_code]:font-mono [&_code]:text-[0.9em]',
  '[&_pre]:rounded-md [&_pre]:border [&_pre]:border-line [&_pre]:bg-hover [&_pre]:px-3 [&_pre]:py-2 [&_pre]:font-mono [&_pre]:text-meta [&_pre_code]:bg-transparent [&_pre_code]:p-0',
  '[&_hr]:my-2 [&_hr]:border-line',
].join(' ')

/** Shift+Enter 는 줄바꿈 (목록 안에서는 다음 항목). 한글 조합 중의 Enter 는 ProseMirror 가 걸러 준다 */
export function RichInput({
  value,
  onChange,
  onEnter,
  enterBreaks,
  onEscape,
  onPaste,
  placeholder,
  label,
  disabled,
  className,
  ref,
  ...p
}: Omit<React.ComponentProps<'div'>, 'onChange' | 'onPaste' | 'ref'> & {
  value: string
  onChange: (markdown: string) => void
  onEnter?: (mod: boolean) => void
  enterBreaks?: boolean
  /** true 를 돌려주면 Esc 를 여기서 끝낸다 */
  onEscape?: () => boolean | void
  /** 붙여넣은 것을 가져갔으면 true */
  onPaste?: (data: DataTransfer) => boolean
  placeholder?: string
  label?: string
  className?: string
  disabled?: boolean
  ref?: React.Ref<RichInputHandle>
}) {
  const handlers = React.useRef<Handlers>({ onEnter, enterBreaks, onEscape, onPaste })
  handlers.current = { onEnter, enterBreaks, onEscape, onPaste }
  const change = React.useRef(onChange)
  change.current = onChange
  const hint = React.useRef(placeholder ?? '')
  hint.current = placeholder ?? ''
  const name = React.useRef(label ?? placeholder ?? '')
  name.current = label ?? placeholder ?? ''
  const look = React.useRef(className)
  look.current = className
  /** 마지막으로 내보낸 값. 밖에서 다른 값이 오면 (보낸 뒤 비우기 · 쓰던 글 되살리기) 내용을 바꾼다 */
  const last = React.useRef(value)

  const editor = useEditor({
    content: value,
    contentType: 'markdown',
    editable: !disabled,
    extensions: [
      ...markdownExtensions(),
      Placeholder.configure({ placeholder: () => hint.current }),
      ComposerKeys.configure({ handlers: () => handlers.current }),
    ],
    editorProps: {
      attributes: () => ({
        'data-rich-input': '',
        'aria-label': name.current,
        ...(hint.current ? { 'aria-placeholder': hint.current } : {}),
        'aria-multiline': 'true',
        class: cn(LOOK, look.current),
      }),
    },
    onUpdate: ({ editor: e }) => {
      const md = markdownOf(e.getMarkdown())
      if (md === last.current) return
      last.current = md
      change.current(md)
    },
  })

  React.useEffect(() => {
    if (value === last.current) return
    last.current = value
    editor.commands.setContent(value, { contentType: 'markdown', emitUpdate: false })
  }, [editor, value])

  React.useEffect(() => editor.setEditable(!disabled, false), [editor, disabled])

  // 안내 글이 바뀌면 (화면 · 폴더를 옮기면) 장식과 aria 를 다시 그린다
  React.useEffect(() => editor.view.setProps({}), [editor, placeholder, label, className])

  React.useImperativeHandle(
    ref,
    () => ({
      focus: () => void editor.commands.focus(editor.isFocused ? null : 'end'),
      blur: () => void editor.commands.blur(),
    }),
    [editor],
  )

  return <EditorContent editor={editor} {...p} />
}

/** 폼 안의 마크다운 글 칸 (`Textarea` 자리). Enter 는 줄바꿈, ⌘Enter 는 `onSubmit` */
export function MarkdownArea({
  value,
  onChange,
  onSubmit,
  label,
  placeholder,
  disabled,
  className,
  id,
}: {
  value: string
  onChange: (markdown: string) => void
  onSubmit?: () => void
  label: string
  placeholder?: string
  disabled?: boolean
  className?: string
  id?: string
}) {
  return (
    <RichInput
      id={id}
      value={value}
      onChange={onChange}
      onEnter={onSubmit ? () => onSubmit() : undefined}
      enterBreaks
      label={label}
      placeholder={placeholder}
      disabled={disabled}
      className={cn(
        'w-full overflow-y-auto rounded-md border border-input bg-panel px-2.5 py-2 text-sub leading-normal text-ink transition-colors focus-visible:border-ring focus-visible:outline-none',
        disabled && 'opacity-50',
        className,
      )}
    />
  )
}
