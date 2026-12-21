// 할 일 · 대화에 붙이는 파일: 보내기 전의 첨부(고르기 · 끌어 놓기 · 붙여넣기) · 서버로 보내기 · 보낸 파일 보기와 지우기.
import { AlertDialog, Button, FileChip, type FileKind, IconButton, type IncomingFiles, Popover, PopoverContent, PopoverTrigger, toast } from '@tting-task-manager/ui'
import { Paperclip, Trash2 } from 'lucide-react'
import * as React from 'react'
import { call, CallError, errorText, openFile, openLocalPath } from '../api'
import type { AttachedFile, SentFile } from '../api-types'
import { t, useT } from '../i18n'
import { act, useLatest } from '../shell/data'

/** 보내지 않은 첨부. `id` 는 서버에 올린 뒤에 생긴다 */
export interface DraftFile {
  key: string
  blob: Blob
  name: string
  mime: string
  size: number
  /** 그림이면 미리 그림 주소 */
  thumb: string | null
  pasted: boolean
  id?: string
}

/** 한 번에 보내는 조각 */
const PART = 6 * 1024 * 1024

const KINDS: [FileKind, RegExp][] = [
  ['sheet', /\.(xlsx?|csv|tsv|numbers|ods)$/i],
  ['archive', /\.(zip|tar|gz|tgz|7z|rar|dmg)$/i],
  ['text', /\.(pdf|docx?|pptx?|key|pages|hwpx?|txt|md|json|ya?ml|html?|log|rtf)$/i],
]

export function fileKind(name: string, mime: string): FileKind {
  const head = mime.split('/')[0]
  if (head === 'image' || head === 'video' || head === 'audio') return head
  return KINDS.find(([, re]) => re.test(name))?.[0] ?? (head === 'text' ? 'text' : 'other')
}

export function fileSize(n: number): string {
  if (n < 1024) return `${n} B`
  if (n < 1024 ** 2) return `${Math.round(n / 1024)} KB`
  return n < 1024 ** 3 ? `${(n / 1024 ** 2).toFixed(1)} MB` : `${(n / 1024 ** 3).toFixed(1)} GB`
}

/** 화면 캡처처럼 이름 없이 붙여넣은 그림은 웹뷰가 `image.png` 로 준다 */
const nameless = (name: string) => !name || /^image\.\w+$/i.test(name)

const drafts = new Map<string, DraftFile[]>()
const subs = new Set<() => void>()
const put = (key: string, files: DraftFile[]) => {
  if (files.length) drafts.set(key, files)
  else drafts.delete(key)
  subs.forEach((f) => f())
}
const NONE: DraftFile[] = []

export function useDraftFiles(key: string): DraftFile[] {
  return React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => {
        subs.delete(f)
      }
    },
    () => drafts.get(key) ?? NONE,
  )
}

/** 고른 · 놓은 · 붙여넣은 파일을 더한다. 읽을 수 없는 것만 이유를 알리고 뺀다 */
export async function addFiles(key: string, got: IncomingFiles, from: 'pick' | 'drop' | 'paste'): Promise<void> {
  for (const name of got.folders) toast(t('shell.float_folder', { name }), { level: 'warn' })
  for (const f of got.files) {
    try {
      await f.slice(0, 1).arrayBuffer()
    } catch {
      toast(t('shell.float_unreadable', { name: f.name }), { level: 'warn' })
      continue
    }
    const ext = /\.\w+$/.exec(f.name)?.[0] ?? `.${f.type.split('/')[1] ?? 'png'}`
    const made: DraftFile = {
      key: crypto.randomUUID(),
      blob: f,
      name: from === 'paste' && nameless(f.name) ? `${t('shell.float_pasted')}${ext}` : f.name,
      mime: f.type,
      size: f.size,
      thumb: f.type.startsWith('image/') ? URL.createObjectURL(f) : null,
      pasted: from === 'paste',
    }
    put(key, [...(drafts.get(key) ?? []), made])
  }
}

const release = (f: DraftFile) => f.thumb && URL.revokeObjectURL(f.thumb)

export function removeFile(key: string, file: DraftFile): void {
  release(file)
  put(key, (drafts.get(key) ?? []).filter((f) => f.key !== file.key))
  if (file.id) void call('files.remove', { id: file.id }).catch(() => {})
}

/** 보내는 순간 입력을 비운다. 보내지 못했으면 `back` 으로 되돌린다 */
export function takeFiles(key: string): { sent: () => void; back: () => void } {
  const held = drafts.get(key) ?? []
  put(key, [])
  return { sent: () => held.forEach(release), back: () => put(key, [...held, ...(drafts.get(key) ?? [])]) }
}

const base64 = (b: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader()
    r.onload = () => ok(String(r.result).replace(/^data:[^,]*,?/, ''))
    r.onerror = () => no(r.error)
    r.readAsDataURL(b)
  })

/** 서버에 사본을 만든다. 하나라도 못 올리면 그 이유를 알리고 null (붙인 파일은 입력에 남는다) */
export async function uploadFiles(files: DraftFile[], progress: (done: number) => void): Promise<string[] | null> {
  const total = files.reduce((n, f) => n + f.size, 0) || 1
  let done = 0
  for (const f of files) {
    if (!f.id) {
      let id: string | undefined
      let offset = 0
      try {
        do {
          const part = f.blob.slice(offset, offset + PART)
          const r = await call('files.put', { ...(id ? { id } : { name: f.name, mime: f.mime }), offset, data: part.size ? await base64(part) : '' })
          id = r.id
          offset += part.size
          progress((done + offset) / total)
        } while (offset < f.size)
      } catch (e) {
        if (id) void call('files.remove', { id }).catch(() => {})
        toast(t('shell.float_not_sent', { name: f.name }), { level: 'error', description: errorText(e) })
        return null
      }
      f.id = id
    }
    done += f.size
  }
  return files.map((f) => f.id!)
}

/** 입력 위의 첨부 줄 */
export function DraftFiles({ draft, files, disabled }: { draft: string; files: DraftFile[]; disabled?: boolean }) {
  const tr = useT()
  return files.map((f) => (
    <FileChip
      key={f.key}
      name={f.name}
      detail={f.pasted ? `${tr('shell.float_clipboard')} · ${fileSize(f.size)}` : fileSize(f.size)}
      kind={fileKind(f.name, f.mime)}
      thumb={f.thumb}
      labels={{ remove: tr('shell.float_remove', { name: f.name }) }}
      onRemove={disabled ? undefined : () => removeFile(draft, f)}
    />
  ))
}

/** 파일 고르기 단추 (여러 개) */
export function AttachButton({ onPick, disabled }: { onPick: (files: File[]) => void; disabled?: boolean }) {
  const tr = useT()
  const input = React.useRef<HTMLInputElement>(null)
  return (
    <>
      <IconButton size="sm" label={tr('shell.float_attach')} disabled={disabled} onClick={() => input.current?.click()} data-testid="float-attach">
        <Paperclip />
      </IconButton>
      <input
        ref={input}
        type="file"
        multiple
        hidden
        aria-label={tr('shell.float_attach')}
        onChange={(e) => {
          onPick(Array.from(e.target.files ?? []))
          e.target.value = ''
        }}
      />
    </>
  )
}

const THUMB_MAX = 30 * 1024 * 1024
const thumbs = new Map<string, Promise<string | null>>()

function useThumb(f: AttachedFile): string | null {
  const [url, setUrl] = React.useState<string | null>(null)
  React.useEffect(() => {
    if (!f.mime.startsWith('image/') || f.size > THUMB_MAX) return
    let live = true
    let got = thumbs.get(f.id)
    if (!got) {
      got = call('files.image', { id: f.id }).then((r) => r.url, () => null)
      thumbs.set(f.id, got)
    }
    void got.then((u) => live && setUrl(u))
    return () => {
      live = false
    }
  }, [f.id])
  return url
}

async function open(f: AttachedFile): Promise<void> {
  try {
    if (!(await openFile(f.id))) toast(t('chat.file_app_only'), { level: 'info' })
  } catch (e) {
    toast(errorText(e), { level: 'error' })
  }
}

function Sent({ f, gone, detail, action }: { f: AttachedFile; gone?: boolean; detail?: string; action?: React.ReactNode }) {
  const tr = useT()
  const thumb = useThumb(f)
  return (
    <div className="flex min-w-0 items-center gap-1">
      <FileChip
        className={action ? 'max-w-none flex-1' : undefined}
        name={f.name}
        kind={fileKind(f.name, f.mime)}
        thumb={gone ? null : thumb}
        faded={gone}
        detail={gone ? tr('common.deleted') : [fileSize(f.size), detail].filter(Boolean).join(' · ')}
        onOpen={gone ? undefined : () => void open(f)}
      />
      {action}
    </div>
  )
}

/** 메시지와 함께 보낸 파일. 그림이 아닌 것은 모델에게 경로로 알렸다고 보인다 */
export function SentFiles({ files, have }: { files: SentFile[]; have: Set<string> | null }) {
  const tr = useT()
  return (
    <div className="flex flex-wrap gap-2" data-testid="sent-files">
      {files.map((f) => (
        <Sent key={f.id} f={f} gone={!!have && !have.has(f.id)} detail={f.inline ? undefined : tr('chat.file_path')} />
      ))}
    </div>
  )
}

/** 이 할 일 · 대화의 첨부 목록. 하나도 없으면 그리지 않는다 */
export function FilesButton({ task, session, active = true }: { task?: string; session?: string; active?: boolean }) {
  const tr = useT()
  const list = useLatest('files.list', { ...(task ? { task } : {}), ...(session ? { session } : {}) }, { active, scopes: ['files', 'chat'] })
  const [gone, setGone] = React.useState<AttachedFile | null>(null)
  const items = list.data?.items ?? []
  if (!items.length) return null
  return (
    <>
      <Popover>
        <PopoverTrigger asChild>
          <Button size="sm" variant="ghost" data-testid="files-button">
            <Paperclip />
            {tr('chat.files')} {items.length}
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-popover p-2">
          <div className="flex max-h-scroll flex-col gap-1.5 overflow-y-auto" data-testid="files-list">
            {items.map((f) => (
              <Sent
                key={f.id}
                f={f}
                action={
                  <IconButton size="sm" label={tr('shell.float_remove', { name: f.name })} onClick={() => setGone(f)}>
                    <Trash2 />
                  </IconButton>
                }
              />
            ))}
          </div>
        </PopoverContent>
      </Popover>
      <AlertDialog
        open={!!gone}
        onOpenChange={(o) => !o && setGone(null)}
        title={tr('chat.file_delete_title')}
        description={tr('chat.file_delete_body', { name: gone?.name ?? '' })}
        confirmLabel={tr('common.delete')}
        cancelLabel={tr('common.cancel')}
        danger
        onConfirm={() => gone && void act('files.remove', { id: gone.id }).then(list.reload)}
      />
    </>
  )
}

/** 대화 속 파일 경로 링크를 누르면: 앱에서는 열고(실행되는 것은 폴더에서), 없으면 짧게 알린다 */
export async function openChatPath(path: string): Promise<void> {
  try {
    const r = await openLocalPath(path)
    if (r === null) toast(t('chat.path_app_only'), { level: 'info', description: path })
    else if (r === 'revealed') toast(t('chat.path_revealed'), { level: 'info', description: path })
  } catch (e) {
    toast(e instanceof CallError && e.code === 'not_found' ? t('chat.path_missing', { path }) : errorText(e), { level: 'error' })
  }
}
