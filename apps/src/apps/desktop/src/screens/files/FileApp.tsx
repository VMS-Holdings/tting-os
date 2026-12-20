// 파일 앱(메모장 · 문서 · 시트 · 슬라이드)의 공통 틀. 주소에 파일이 있으면 읽어 고치고 저장하고, 없으면 바탕화면 폴더의 파일 목록을 보인다.
// 저장은 읽은 뒤에 디스크에서 바뀐 파일을 덮어쓰지 않는다.
import { Button, EmptyState, ErrorLine, FileGlyph, ScrollArea, SkeletonList, toast } from '@tting-os/ui'
import { FilePlus2, Files, Save } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go, type Route } from '../../shell/nav'
import { APP_LABEL } from '../../shell/os/apps'
import { appFor, type FileApp } from '../disk/model'

const EXT: Record<FileApp, string> = { notepad: '.txt', doc: '.md', sheet: '.csv', slide: '.slides.md' }

/** 앱마다 마지막으로 연 파일. Dock 에서 앱을 다시 눌러도 쓰던 파일로 돌아온다 */
const last = new Map<FileApp, { root: string; path: string }>()

export interface OpenFile {
  text: string
  setText: (text: string) => void
}

/** 화면이 `Screen` 에 그대로 넘기는 머리 줄과, 파일을 받아 본문을 그리는 함수 */
export interface FileAppParts {
  frame: { title: string; lead?: React.ReactNode; actions?: React.ReactNode }
  body: (render: (file: OpenFile) => React.ReactNode) => React.ReactNode
}

function FileHome({ app, active, template }: { app: FileApp; active: boolean; template: string }) {
  const t = useT()
  const desk = useLatest('disk.roots', {}, { active, scopes: ['disk'] }).data?.items.find((r) => r.builtin)
  const list = useLatest('disk.list', { root: desk?.path ?? '' }, { active, skip: !desk, scopes: ['disk'] })
  const files = (list.data?.items ?? []).filter((e) => e.kind === 'file' && appFor(e.name) === app)
  const create = async () => {
    if (!desk || !list.data) return
    const taken = new Set(list.data.items.map((e) => e.name))
    const stem = t('disk.untitled_file').replace(/\.[a-z]+$/, '')
    let name = stem + EXT[app]
    for (let n = 2; taken.has(name); n++) name = `${stem} ${n}${EXT[app]}`
    if (!(await act('disk.create', { root: desk.path, name, kind: 'file' }))) return
    if (template) await act('disk.write', { root: desk.path, path: name, text: template })
    go({ screen: app, key: desk.path, doc: name })
  }
  const add = (
    <Button onClick={() => void create()} data-testid="file-new">
      <FilePlus2 />
      {t('disk.new_file')}
    </Button>
  )
  if (!list.data) return <SkeletonList className="p-4" rows={4} />
  if (!files.length) return <EmptyState className="h-full" icon={<FilePlus2 />} title={t('os.file_home_title')} description={t('os.file_home_desc')} action={add} />
  return (
    <ScrollArea className="min-h-0 flex-1">
      <div className="flex flex-col gap-1 p-4" data-testid="file-home">
        <p className="px-2 pb-2 text-sub text-ink2">{t('os.file_home_desc')}</p>
        {files.map((f) => (
          <button
            key={f.name}
            type="button"
            data-file={f.name}
            className="flex h-8 items-center gap-2 rounded-md px-2 text-left text-sub text-ink hover:bg-hover"
            onClick={() => desk && go({ screen: app, key: desk.path, doc: f.name })}
          >
            <FileGlyph className="size-4 shrink-0" />
            <span className="min-w-0 flex-1 truncate">{f.name}</span>
          </button>
        ))}
        <div className="pt-3">{add}</div>
      </div>
    </ScrollArea>
  )
}

/** `template` 은 새 파일에 처음 넣는 글 */
export function useFileApp(app: FileApp, { route, active }: { route: Route; active: boolean }, template = ''): FileAppParts {
  const t = useT()
  const [, redraw] = React.useState(0)
  if (route.key && route.doc) last.set(app, { root: route.key, path: route.doc })
  const { root, path } = last.get(app) ?? { root: '', path: '' }
  const open = Boolean(root && path)
  const toList = () => {
    last.delete(app)
    go({ screen: app })
    redraw((n) => n + 1)
  }
  const read = useLatest('disk.read', { root, path }, { active, skip: !open, scopes: ['disk'] })
  const [draft, setDraft] = React.useState<string | null>(null)
  const [saved, setSaved] = React.useState<{ text: string; modified_ms: number } | null>(null)
  React.useEffect(() => {
    setDraft(null)
    setSaved(null)
  }, [root, path])

  const title = t(APP_LABEL[app])
  if (!open) return { frame: { title }, body: () => <FileHome app={app} active={active} template={template} /> }

  const base = saved && read.data && saved.modified_ms >= read.data.modified_ms ? saved : read.data
  const dirty = draft !== null && base !== undefined && draft !== base.text
  const save = async () => {
    if (!dirty || draft === null || !base) return
    const done = await act('disk.write', { root, path, text: draft, expect_ms: base.modified_ms })
    if (!done) return
    setSaved({ text: draft, modified_ms: done.modified_ms })
    toast(t('common.saved'))
  }
  const onKey = (e: React.KeyboardEvent) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
      e.preventDefault()
      void save()
    }
  }
  return {
    frame: {
      title,
      lead: (
        <span className="flex min-w-0 items-center gap-2 text-sub text-ink2" data-testid="file-name">
          <span className="truncate">{path.slice(path.lastIndexOf('/') + 1)}</span>
          {dirty ? <span className="shrink-0 text-accent">{t('os.file_unsaved')}</span> : null}
        </span>
      ),
      actions: (
        <>
          <Button variant="ghost" onClick={toList} data-testid="file-list">
            <Files />
            {t('os.file_list')}
          </Button>
          <Button disabled={!dirty} onClick={() => void save()} data-testid="file-save">
          <Save />
            {t('common.save')}
          </Button>
        </>
      ),
    },
    body: (render) => (
      <div className="flex min-h-0 flex-1 flex-col" onKeyDown={onKey} data-testid={`file-app-${app}`}>
        {read.error ? (
          <ErrorLine className="p-4" onRetry={read.reload} retryLabel={t('common.retry')}>
            {read.error}
          </ErrorLine>
        ) : base ? (
          render({ text: draft ?? base.text, setText: setDraft })
        ) : (
          <SkeletonList className="p-4" rows={6} />
        )}
      </div>
    ),
  }
}

export const EDITOR = 'size-full resize-none bg-transparent p-4 font-mono text-sub leading-relaxed text-ink outline-none'
