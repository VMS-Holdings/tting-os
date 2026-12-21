// 대화가 만든 파일 칸: 파일마다 탭, 미리 보기 · 원문(코드는 전체 · 고친 부분), 새 파일 따라 보기. 보기만 한다.
import { Button, Dot, EmptyState, type PaneControl, PaneHead, Segmented, Spinner, Tabs, TabsList, TabsTrigger, toast } from '@tting-task-manager/ui'
import { ExternalLink, FileText } from 'lucide-react'
import * as React from 'react'
import { openChatFile } from '../../api'
import type { ChatFile } from '../../api-types'
import { ago, useT } from '../../i18n'
import { useChatEvents } from '../../parts/live-chat'
import { FileViewer, hasSource } from '../../parts/preview/FileViewer'
import { kindIcon } from '../../parts/preview/OutputView'
import { useLatest } from '../../shell/data'
import { ClosePane } from './SplitMenu'
import { useStored } from '../../parts/stored'

const EVENTS: ReadonlySet<string> = new Set(['tool', 'tool_result', 'done', 'closed'])

/** 폴더 이름 하나 (`/Users/…/acme/report.md` → `acme`) */
const folderOf = (path: string) => path.split(/[\\/]/).at(-2) ?? ''

/** 앞서 본 목록과 견줘 새로 쓰거나 고친 파일 */
export function touched(before: ReadonlyMap<string, string>, now: readonly ChatFile[]): ChatFile[] {
  return now.filter((f) => before.get(f.id) !== stamp(f))
}
export const stamp = (f: ChatFile) => `${f.mtime ?? ''}:${f.writing}`

export function FilesPane({ session, value, onChange, active, pane, onClose }: { session: string; value: string | null; onChange: (file: string) => void; active: boolean; pane: PaneControl; onClose: () => void }) {
  const t = useT()
  const got = useLatest('chat.files', { session }, { active, scopes: ['chat_files'] })
  useChatEvents(session, (c) => EVENTS.has(c.type) && got.reload())
  const files = got.data?.items ?? []
  const [follow, setFollow] = useStored('files-follow', true)
  const [source, setSource] = React.useState(false)
  const [fresh, setFresh] = React.useState<ReadonlySet<string>>(() => new Set())
  const seen = React.useRef<Map<string, string> | null>(null)
  const current = files.find((f) => f.id === value) ?? files.at(-1)
  React.useEffect(() => {
    if (!got.data) return
    const before = seen.current
    seen.current = new Map(got.data.items.map((f) => [f.id, stamp(f)]))
    if (!before) {
      // 처음 보인 파일을 붙잡는다: 고르지 않았어도 새 파일이 읽던 것을 밀어내지 않는다
      const first = got.data.items.at(-1)
      if (!value && first) onChange(first.id)
      return
    }
    const changed = touched(before, got.data.items)
    const last = changed.at(-1)
    if (!last) return
    if (follow) onChange(last.id)
    else setFresh((s) => new Set([...s, ...changed.map((f) => f.id)]))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [got.data])
  const pick = (id: string) => {
    setFresh((s) => new Set([...s].filter((x) => x !== id)))
    onChange(id)
  }
  return (
    <div className="flex h-full min-h-0 flex-col" data-testid="files-pane">
      <PaneHead
        {...pane.grip({ title: current?.name ?? t('chat.made_files') })}
        leading={
          files.length ? (
            <div className="no-scrollbar min-w-0 overflow-x-auto">
              <Tabs value={current?.id ?? ''} onValueChange={pick}>
                <TabsList variant="segment" aria-label={t('chat.made_files')}>
                  {files.map((f) => (
                    <TabsTrigger key={f.id} value={f.id} title={f.path} data-testid="file-tab">
                      {kindIcon(f.kind)}
                      <span className="max-w-48 truncate">{f.name}</span>
                      {f.writing ? <Spinner className="size-3 border-input border-t-warn" label={t('chat.file_writing')} /> : fresh.has(f.id) && f.id !== current?.id ? <Dot tone="accent" label={t('chat.file_fresh')} /> : null}
                    </TabsTrigger>
                  ))}
                </TabsList>
              </Tabs>
            </div>
          ) : undefined
        }
        title={files.length ? undefined : t('chat.made_files')}
        actions={<ClosePane onClose={onClose} />}
      />
      {current ? (
        <>
          <div className="flex min-h-9 shrink-0 flex-wrap items-center gap-x-2 gap-y-1 px-3 py-1">
            <span className="min-w-0 flex-1 truncate text-meta text-ink2" title={current.path}>
              {current.writing ? t('chat.file_writing') : [folderOf(current.path), current.mtime ? ago(current.mtime) : null].filter(Boolean).join(' · ')}
            </span>
            <Button size="sm" variant="ghost" onClick={() => void openChatFile(current.id).then((ok) => ok || toast(current.path))}>
              <ExternalLink />
              {t('chat.output_open')}
            </Button>
            {hasSource(current.kind) ? (
              <Segmented
                aria-label={t('chat.file_view')}
                value={source ? 'source' : 'view'}
                onChange={(v) => setSource(v === 'source')}
                options={
                  current.kind === 'code'
                    ? [
                        { value: 'source', label: t('chat.file_all') },
                        { value: 'view', label: t('chat.file_changed') },
                      ]
                    : [
                        { value: 'view', label: t('chat.output_preview') },
                        { value: 'source', label: t('chat.file_source') },
                      ]
                }
              />
            ) : null}
            <Button size="sm" variant={follow ? 'secondary' : 'ghost'} aria-pressed={follow} onClick={() => setFollow(!follow)} data-testid="files-follow">
              <Dot tone={follow ? 'ok' : 'idle'} />
              {t('chat.file_follow')}
            </Button>
          </div>
          <div className="min-h-0 flex-1 border-t border-line">
            <FileViewer key={current.id} file={current} source={source} active={active} />
          </div>
        </>
      ) : got.data ? (
        <EmptyState className="h-full" icon={<FileText />} title={t('chat.made_files_none')} />
      ) : null}
    </div>
  )
}
