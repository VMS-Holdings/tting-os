// 마크다운 입력칸 (TipTap): `# ` 제목 · `- ` 목록 · `**굵게**` 가 쓰는 자리에서 바로 서식으로 보이고, 값은 마크다운 글이다.
import { type AnyExtension, Extension } from '@tiptap/core'
import Image from '@tiptap/extension-image'
import { TaskItem, TaskList } from '@tiptap/extension-list'
import { TableKit } from '@tiptap/extension-table'
import { Placeholder } from '@tiptap/extensions'
import { Markdown } from '@tiptap/markdown'
import { Slice } from '@tiptap/pm/model'
import { Plugin } from '@tiptap/pm/state'
import { EditorContent, NodeViewWrapper, ReactNodeViewRenderer, type ReactNodeViewProps, useEditor } from '@tiptap/react'
import StarterKit from '@tiptap/starter-kit'
import { Image as ImageIcon } from 'lucide-react'
import { Marked, type marked } from 'marked'
import * as React from 'react'
import { type Caret, caretPos } from '../lib/caret'
import { cn } from '../lib/cn'

export interface RichInputHandle {
  /** 커서를 그 글자에 둔다. 없으면 맨 끝 */
  focus: (at?: Caret | null) => void
  blur: () => void
  /** 커서 자리에 (초점이 없으면 맨 끝에) 마크다운을 넣는다 */
  insert: (markdown: string) => void
  /** 고른 부분의 마크다운 */
  selected: () => string
}

export type ImageRender = (src: string, alt: string) => React.ReactNode
const ImageRenderer = React.createContext<ImageRender | null>(null)

function ImageView({ node, selected }: ReactNodeViewProps) {
  const render = React.useContext(ImageRenderer)
  const src = String(node.attrs.src ?? '')
  const alt = String(node.attrs.alt ?? '')
  return (
    <NodeViewWrapper data-drag-handle className={cn('w-fit max-w-full rounded-lg', selected && 'ring-2 ring-accent')}>
      {render ? (
        render(src, alt)
      ) : (
        <span className="inline-flex max-w-full items-center gap-1.5 rounded-md bg-hover px-2 py-1 text-meta text-ink2">
          <ImageIcon className="size-3.5 shrink-0" />
          <span className="truncate">{alt || src}</span>
        </span>
      )}
    </NodeViewWrapper>
  )
}

const ImageWithView = Image.extend({
  addNodeView() {
    return ReactNodeViewRenderer(ImageView)
  },
})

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

/** 입력기가 조합 중인 Enter(`isComposing` · keyCode 229)는 보내지도 줄을 바꾸지도 않는다. ProseMirror 는 조합 이벤트를 본 때만 거른다 */
export const ComposingEnter = Extension.create({
  name: 'composingEnter',
  priority: 1001,
  addProseMirrorPlugins() {
    return [new Plugin({ props: { handleKeyDown: (_view, e) => e.key === 'Enter' && (e.isComposing || e.keyCode === 229) } })]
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
            // 한글을 조합하는 중의 Esc 는 입력기의 것이다
            if (event.key !== 'Escape' || event.isComposing || event.keyCode === 229 || !h().onEscape?.()) return false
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

export const markdownExtensions = (image: AnyExtension = Image) => [
  StarterKit.configure({ underline: false, link: { openOnClick: false, autolink: false, linkOnPaste: false } }),
  image,
  TaskList,
  TaskItem.configure({ nested: true, a11y: { checkboxLabel: (node) => node.textContent || '…' } }),
  TableKit.configure({ table: { resizable: false } }),
  LiteralMarkdown.configure({ marked: literalMarked() as unknown as typeof marked }),
]

export const markdownOf = (md: string) => md.replace(/^\n+/, '').replace(/\s+$/, '')

const LOOK = [
  'block outline-none whitespace-pre-wrap [overflow-wrap:anywhere]',
  '[&_.is-editor-empty:first-child]:before:pointer-events-none [&_.is-editor-empty:first-child]:before:float-left [&_.is-editor-empty:first-child]:before:h-0 [&_.is-editor-empty:first-child]:before:text-ink2 [&_.is-editor-empty:first-child]:before:content-[attr(data-placeholder)]',
  '[&>*+*]:mt-1 [&>p+p]:mt-0 [&>*+h1]:mt-4 [&>*+h2]:mt-3 [&>*+h3]:mt-2',
  '[&_h1]:text-[1.5em] [&_h1]:leading-[1.3] [&_h2]:text-[1.25em] [&_h2]:leading-[1.35] [&_h3]:text-[1.1em] [&_h1]:font-semibold [&_h2]:font-semibold [&_h3]:font-semibold [&_h4]:font-semibold [&_h5]:font-semibold [&_h6]:font-semibold',
  '[&_ul]:list-disc [&_ul]:pl-5 [&_ol]:list-decimal [&_ol]:pl-5 [&_li]:marker:text-ink2',
  '[&_strong]:font-semibold [&_a]:underline [&_a]:decoration-accent [&_a]:underline-offset-4',
  '[&_blockquote]:border-l-2 [&_blockquote]:border-accent [&_blockquote]:pl-3 [&_blockquote]:text-ink2',
  '[&_code]:rounded-[4px] [&_code]:bg-hover [&_code]:px-1 [&_code]:py-0.5 [&_code]:font-mono [&_code]:text-[0.9em]',
  '[&_pre]:rounded-md [&_pre]:border [&_pre]:border-line [&_pre]:bg-hover [&_pre]:px-3 [&_pre]:py-2 [&_pre]:font-mono [&_pre]:text-meta [&_pre_code]:bg-transparent [&_pre_code]:p-0',
  '[&_hr]:my-2 [&_hr]:border-line',
  '[&_ul[data-type=taskList]]:list-none [&_ul[data-type=taskList]]:pl-0.5 [&_ul[data-type=taskList]>li]:flex [&_ul[data-type=taskList]>li]:items-start [&_ul[data-type=taskList]>li]:gap-2',
  '[&_ul[data-type=taskList]>li>label]:relative [&_ul[data-type=taskList]>li>label]:mt-[0.15em] [&_ul[data-type=taskList]>li>label>input]:size-3.5 [&_ul[data-type=taskList]>li>label>input]:accent-accent [&_ul[data-type=taskList]>li>div]:min-w-0 [&_ul[data-type=taskList]>li>div]:flex-1',
  '[&_li[data-checked=true]>div]:text-ink2 [&_li[data-checked=true]>div]:line-through',
  '[&_.tableWrapper]:my-2 [&_.tableWrapper]:overflow-x-auto [&_table]:w-full [&_table]:border-collapse [&_.selectedCell]:bg-accent-soft',
  '[&_th]:border-b [&_th]:border-line [&_th]:px-2 [&_th]:py-1.5 [&_th]:text-left [&_th]:font-semibold [&_th]:text-ink2 [&_td]:border-b [&_td]:border-line [&_td]:px-2 [&_td]:py-1.5 [&_td]:align-top',
].join(' ')

/** Shift+Enter 는 줄바꿈 (목록 안에서는 다음 항목). 한글 조합 중의 Enter 는 `ComposingEnter` 가 거른다 */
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
  renderImage,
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
  /** 본문 속 그림. 없으면 이름만 보인다 (먼 주소를 불러오지 않는다) */
  renderImage?: ImageRender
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
  /** 밖에서 온 글과 편집기가 그것을 다듬은 글 (목록 뒤의 빈 줄 · `* ` → `- `). 다듬기만 한 것은 바뀐 것이 아니다 */
  const given = React.useRef<{ value: string; tidy: string }>(undefined)

  const editor = useEditor({
    content: value,
    contentType: 'markdown',
    editable: !disabled,
    extensions: [
      ...markdownExtensions(ImageWithView),
      Placeholder.configure({ placeholder: () => hint.current }),
      ComposingEnter,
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
      const now = markdownOf(e.getMarkdown())
      const md = now === given.current?.tidy ? given.current.value : now
      if (md === last.current) return
      last.current = md
      change.current(md)
    },
  })

  given.current ??= { value, tidy: markdownOf(editor.getMarkdown()) }

  React.useEffect(() => {
    if (value === last.current) return
    last.current = value
    editor.commands.setContent(value, { contentType: 'markdown', emitUpdate: false })
    given.current = { value, tidy: markdownOf(editor.getMarkdown()) }
  }, [editor, value])

  React.useEffect(() => editor.setEditable(!disabled, false), [editor, disabled])

  // 안내 글이 바뀌면 (화면 · 폴더를 옮기면) 장식과 aria 를 다시 그린다
  React.useEffect(() => editor.view.setProps({}), [editor, placeholder, label, className])

  React.useImperativeHandle(
    ref,
    () => ({
      focus: (at) => {
        const end = editor.isFocused ? null : 'end'
        // 초점을 받으면 편집기가 문서를 고칠 수 있다(목록 뒤의 빈 줄). WebKit 은 명령 도중에 초점을 받아 그 명령이 깨지므로 먼저 준다
        editor.view.dom.focus({ preventScroll: true })
        editor.commands.focus(at ? caretPos(editor.state.doc, at) : end)
      },
      blur: () => void editor.commands.blur(),
      insert: (md) => {
        const { doc, selection } = editor.state
        const tail = doc.lastChild
        const end = tail?.type.name === 'paragraph' && !tail.content.size ? { from: doc.content.size - tail.nodeSize, to: doc.content.size } : doc.content.size
        editor.chain().insertContentAt(editor.isFocused ? selection.to : end, md, { contentType: 'markdown' }).run()
      },
      selected: () => {
        const { selection } = editor.state
        return selection.empty ? '' : editor.markdown!.serialize({ type: 'doc', content: selection.content().content.toJSON() })
      },
    }),
    [editor],
  )

  return (
    <ImageRenderer.Provider value={renderImage ?? null}>
      <EditorContent editor={editor} {...p} />
    </ImageRenderer.Provider>
  )
}

/** 마크다운 글 칸 (`Textarea` 자리). Enter 는 줄바꿈, ⌘Enter 는 `onSubmit`, Esc 는 `onEscape` */
export function MarkdownArea({
  value,
  onChange,
  onSubmit,
  onEscape,
  label,
  placeholder,
  disabled,
  className,
  id,
  ref,
}: {
  value: string
  onChange: (markdown: string) => void
  onSubmit?: () => void
  onEscape?: () => void
  label: string
  placeholder?: string
  disabled?: boolean
  className?: string
  id?: string
  ref?: React.Ref<RichInputHandle>
}) {
  return (
    <RichInput
      ref={ref}
      id={id}
      value={value}
      onChange={onChange}
      onEnter={onSubmit ? () => onSubmit() : undefined}
      onEscape={onEscape ? () => (onEscape(), true) : undefined}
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
