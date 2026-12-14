// 디자인 시안 미리 보기: 스크립트 끈 iframe · 요소 클릭 = 앵커 코멘트 · 드래그 = 인용 코멘트 · 보내기 · 반영 표시
import {
  Button,
  CommentItem,
  EmptyState,
  ErrorLine,
  ResizeHandle,
  ScrollArea,
  SkeletonList,
  Split,
  SplitPanel,
  Textarea,
  tokensCssRaw,
  toast,
} from '@tting-os/ui'
import { MousePointerClick, Send, X } from 'lucide-react'
import * as React from 'react'
import type { PreviewComment, Run } from '../../api-types'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'

type Target = { anchor: string } | { quote: string }

// iframe 안에 넣는 표시 규칙 (색은 토큰 변수)
const PREVIEW_CSS = `${tokensCssRaw}
[data-anchor]{cursor:pointer}
[data-anchor]:hover{outline:2px solid var(--accent);outline-offset:2px}
[data-tting-os-pick]{outline:2px solid var(--accent)!important;outline-offset:2px;background:var(--accent-soft)}
[data-tting-os-flash]{outline:3px solid var(--accent)!important;outline-offset:3px}`

/** HTML 의 data-addressed="c1 c3" 값 모으기 */
function addressedIn(html: string): Set<number> {
  const out = new Set<number>()
  for (const m of html.matchAll(/data-addressed\s*=\s*["']([^"']+)["']/g)) for (const c of m[1]!.split(/[\s,]+/)) if (/^c\d+$/.test(c)) out.add(Number(c.slice(1)))
  return out
}

export function PreviewPane({ run, active, onSent }: { run: Run; active: boolean; onSent: () => void }) {
  const t = useT()
  const html = useLatest('preview.html', { run: run.id }, { active })
  const comments = useLatest('preview.comments', { run: run.id }, { active })
  const frame = React.useRef<HTMLIFrameElement>(null)
  const [target, setTarget] = React.useState<Target | null>(null)
  const [body, setBody] = React.useState('')
  const [selected, setSelected] = React.useState<string | null>(null)
  const addressed = React.useMemo(() => addressedIn(html.data?.html ?? ''), [html.data])

  // 스크립트 없는 시안 문서에 셸이 클릭 · 드래그를 단다 (allow-same-origin 만)
  const wire = React.useCallback(() => {
    const doc = frame.current?.contentDocument
    if (!doc?.body) return
    const style = doc.createElement('style')
    style.textContent = PREVIEW_CSS
    doc.head.appendChild(style)
    doc.addEventListener('mouseup', (e) => {
      const sel = doc.getSelection()?.toString().trim()
      if (sel && sel.length > 1) {
        setTarget({ quote: sel.slice(0, 200) })
        return
      }
      const el = (e.target as Element | null)?.closest?.('[data-anchor]')
      if (el) {
        e.preventDefault()
        setTarget({ anchor: el.getAttribute('data-anchor') ?? '' })
      }
    })
    doc.addEventListener('click', (e) => {
      if ((e.target as Element | null)?.closest?.('a')) e.preventDefault()
    })
  }, [])

  // 고른 앵커 표시
  React.useEffect(() => {
    const doc = frame.current?.contentDocument
    if (!doc) return
    doc.querySelectorAll('[data-tting-os-pick]').forEach((e) => e.removeAttribute('data-tting-os-pick'))
    if (target && 'anchor' in target) doc.querySelector(`[data-anchor="${CSS.escape(target.anchor)}"]`)?.setAttribute('data-tting-os-pick', '')
  }, [target])

  const flash = (c: PreviewComment) => {
    setSelected(c.id)
    const doc = frame.current?.contentDocument
    if (!doc) return
    let el: Element | null = c.anchor ? doc.querySelector(`[data-anchor="${CSS.escape(c.anchor)}"]`) : null
    if (!el && c.quote) el = [...doc.querySelectorAll('body *')].reverse().find((x) => x.textContent?.includes(c.quote!)) ?? null
    if (!el) return
    el.scrollIntoView({ block: 'center', behavior: 'smooth' })
    el.setAttribute('data-tting-os-flash', '')
    setTimeout(() => el?.removeAttribute('data-tting-os-flash'), 1200)
  }

  const add = async () => {
    if (!target || !body.trim()) return
    const r = await act('preview.add', { run: run.id, ...target, body: body.trim() })
    if (r) {
      setBody('')
      setTarget(null)
      comments.reload()
    }
  }
  const items = comments.data?.items ?? []
  const unsent = items.filter((c) => !c.sent_at).length
  const send = async () => {
    if ((await act('preview.send', { run: run.id })) !== undefined) {
      toast(t('chat.comments_sent', { n: unsent }), { level: 'ok' })
      comments.reload()
      onSent()
    }
  }
  const state = (c: PreviewComment) => (c.addressed || addressed.has(c.n) ? 'addressed' : c.sent_at ? 'sent' : 'draft')

  return (
    <Split orientation="horizontal" className="h-full" storageKey="preview">
      <SplitPanel id="frame" minSize={320}>
        <div className="flex h-full flex-col bg-muted p-3">
          {html.error ? (
            <ErrorLine onRetry={html.reload} retryLabel={t('common.retry')}>{html.error}</ErrorLine>
          ) : html.data ? (
            <iframe
              ref={frame}
              title={t('chat.preview')}
              sandbox="allow-same-origin"
              srcDoc={html.data.html}
              onLoad={wire}
              className="h-full w-full rounded-lg border border-line bg-panel"
              data-testid="preview-frame"
            />
          ) : (
            <SkeletonList rows={6} />
          )}
        </div>
      </SplitPanel>
      <ResizeHandle label={t('chat.resize')} />
      <SplitPanel id="comments" defaultSize={300} minSize={240} maxSize={520} groupResizeBehavior="preserve-pixel-size">
        <div className="flex h-full min-h-0 flex-col bg-bg">
          <div className="flex h-10 shrink-0 items-center gap-2 border-b border-line px-3">
            <span className="text-sub font-semibold text-ink">{t('chat.comments')}</span>
            <span className="text-meta tabular-nums text-ink2">{items.length}</span>
          </div>
          <ScrollArea className="flex-1">
            <div className="flex flex-col p-1.5">
              {items.length === 0 ? (
                <EmptyState compact icon={<MousePointerClick />} title={t('chat.no_comments')} description={t('chat.comment_hint')} />
              ) : (
                items.map((c) => (
                  <CommentItem
                    key={c.id}
                    n={c.n}
                    target={c.anchor ? `#${c.anchor}` : c.quote ? `“${c.quote}”` : undefined}
                    body={c.body}
                    state={state(c)}
                    stateLabel={t(`chat.comment_${state(c)}`)}
                    selected={selected === c.id}
                    onClick={() => flash(c)}
                  />
                ))
              )}
            </div>
          </ScrollArea>
          <div className="flex shrink-0 flex-col gap-2 border-t border-line p-3">
            {target ? (
              <>
                <div className="flex items-center gap-1.5 text-meta text-ink2">
                  <span className="min-w-0 flex-1 truncate font-mono">{'anchor' in target ? `#${target.anchor}` : `“${target.quote}”`}</span>
                  <button type="button" aria-label={t('common.cancel')} className="cursor-default rounded-sm p-0.5 hover:bg-hover hover:text-ink" onClick={() => setTarget(null)}>
                    <X className="size-3.5" />
                  </button>
                </div>
                <Textarea
                  rows={3}
                  autoFocus
                  value={body}
                  placeholder={t('chat.comment_placeholder')}
                  onChange={(e) => setBody(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) void add()
                  }}
                />
                <div className="flex justify-end">
                  <Button size="sm" disabled={!body.trim()} onClick={() => void add()}>
                    {t('chat.add_comment')}
                  </Button>
                </div>
              </>
            ) : (
              <p className="text-meta text-ink2">{t('chat.comment_hint')}</p>
            )}
            <Button variant="primary" size="sm" disabled={!unsent} onClick={() => void send()} data-testid="send-comments">
              <Send />
              {t('chat.send_comments', { n: unsent })}
            </Button>
          </div>
        </div>
      </SplitPanel>
    </Split>
  )
}
