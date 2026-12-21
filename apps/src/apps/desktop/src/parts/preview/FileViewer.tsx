// 대화가 만든 파일 보기 (읽기만): 문서 · HTML 은 그린 모습과 원문, 코드는 줄 번호와 이번 턴에 바뀐 줄, PDF 와 그림은 그대로
import { Button, CodeView, EmptyState, ErrorLine, Markdown, PdfPages, SkeletonList } from '@tting-task-manager/ui'
import { FileQuestion, Play } from 'lucide-react'
import * as React from 'react'
import { livePage, openChatFile, openUrl } from '../../api'
import type { ChatFile, ChatFileKind } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { bytesOf } from './outputs'

export const hasSource = (k: ChatFileKind) => k === 'doc' || k === 'html' || k === 'code'

export function FileViewer({ file, source, active }: { file: ChatFile; source: boolean; active: boolean }) {
  const t = useT()
  if (!file.exists) return <EmptyState className="h-full" icon={<FileQuestion />} title={t('chat.output_missing')} description={file.path} />
  if (hasSource(file.kind)) return <TextFile file={file} source={source} active={active} />
  if (file.kind === 'pdf' || file.kind === 'image') return <DataFile file={file} active={active} />
  return (
    <EmptyState
      className="h-full"
      icon={<FileQuestion />}
      title={file.name}
      description={t('chat.output_other')}
      action={<Button onClick={() => void openChatFile(file.id)}>{t('chat.output_open')}</Button>}
    />
  )
}

function Waiting({ error, reload }: { error: string | null; reload: () => void }) {
  const t = useT()
  return error ? (
    <ErrorLine className="p-4" onRetry={reload} retryLabel={t('common.retry')}>
      {error}
    </ErrorLine>
  ) : (
    <SkeletonList className="p-4" rows={6} />
  )
}

function useAgain(file: ChatFile, reload: () => void) {
  const first = React.useRef(true)
  React.useEffect(() => {
    if (first.current) first.current = false
    else reload()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file.mtime, file.writing])
}

function TextFile({ file, source, active }: { file: ChatFile; source: boolean; active: boolean }) {
  const got = useLatest('chat.file', { id: file.id }, { active })
  useAgain(file, got.reload)
  const d = got.data
  if (!d) return <Waiting error={got.error} reload={got.reload} />
  const text = d.text ?? ''
  if (file.kind === 'html' && !source) return <Page id={file.id} version={file.mtime ?? ''} html={d.html ?? ''} raw={text} />
  if (file.kind === 'doc' && !source)
    return (
      <div className="h-full overflow-auto bg-muted p-3" data-testid="file-doc">
        <div className="mx-auto max-w-page rounded-lg border border-line bg-panel px-8 py-6">
          <Markdown className="[&_h1]:text-title [&_h2]:text-heading [&_h3]:text-body" onLink={(h) => void openUrl(h)}>
            {text}
          </Markdown>
        </div>
      </div>
    )
  return (
    <div className="h-full overflow-auto bg-muted p-3" data-testid="file-code">
      <CodeView text={text} changed={file.kind === 'code' && !source ? d.changed : undefined} />
    </div>
  )
}

/** HTML: 스크립트는 끄고 보인다. 켜면 앱과 떼어 놓은 자리에서 돌린다 */
function Page({ id, version, html, raw }: { id: string; version: string; html: string; raw: string }) {
  const t = useT()
  const scripted = /<script\b/i.test(raw)
  const [on, setOn] = React.useState(false)
  const page = on ? livePage(id, version, raw) : null
  return (
    <div className="flex h-full flex-col bg-muted">
      {scripted ? (
        <div className="flex shrink-0 items-center gap-2 px-3 pt-2 text-meta text-ink2">
          <span className="min-w-0 flex-1 truncate">{t(on ? 'chat.scripts_on' : 'chat.scripts_off')}</span>
          <Button size="sm" aria-pressed={on} onClick={() => setOn(!on)} data-testid="scripts">
            <Play />
            {t(on ? 'chat.scripts_stop' : 'chat.scripts_run')}
          </Button>
        </div>
      ) : null}
      <div className="min-h-0 flex-1 p-3">
        {page ? (
          <iframe key="live" title={t('chat.preview')} sandbox="allow-scripts" {...page} className="size-full rounded-lg border border-line bg-panel" data-testid="file-live" />
        ) : (
          <iframe key={html} title={t('chat.preview')} sandbox="" srcDoc={html} className="size-full rounded-lg border border-line bg-panel" data-testid="file-page" />
        )}
      </div>
    </div>
  )
}

function DataFile({ file, active }: { file: ChatFile; active: boolean }) {
  const got = useLatest('chat.file_data', { id: file.id }, { active })
  useAgain(file, got.reload)
  const [bytes, setBytes] = React.useState<Uint8Array | null>(null)
  const [failed, setFailed] = React.useState<string | null>(null)
  const url = got.data?.url
  const pdf = file.kind === 'pdf'
  React.useEffect(() => {
    if (!url || !pdf) return
    let gone = false
    void bytesOf(url).then((b) => !gone && setBytes(b))
    return () => {
      gone = true
    }
  }, [url, pdf])
  if (!url || got.error || failed) return <Waiting error={got.error ?? failed} reload={got.reload} />
  return (
    <div className="h-full overflow-auto bg-muted p-4" data-testid={pdf ? 'file-pdf' : 'file-image'}>
      {pdf && bytes ? <PdfPages data={bytes} onError={setFailed} /> : null}
      {pdf ? null : <img src={url} alt={file.name} className="mx-auto block max-w-full rounded-sm border border-line bg-paper" />}
    </div>
  )
}
