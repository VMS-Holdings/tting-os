// Note 화면 안 검색: app.search 의 pages 칸 (모든 vault 의 페이지 제목 · 본문 · 상위 페이지 이름)
import { EmptyState, ErrorLine, ScrollArea, Spinner } from '@tting-os/ui'
import { FileText, Search } from 'lucide-react'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { fromTarget, go } from '../../shell/nav'

const SEARCH_DELAY_MS = 250

export function PageSearch({ q, active }: { q: string; active: boolean }) {
  const t = useT()
  const query = useDebounced(q.trim(), SEARCH_DELAY_MS)
  const res = useLatest('app.search', { q: query, sections: ['pages'] }, { active, skip: !query })
  const hits = res.data?.sections.pages ?? []
  const busy = q.trim() !== query || res.loading

  if (res.error)
    return (
      <ErrorLine className="px-3 py-2" onRetry={res.reload} retryLabel={t('common.retry')}>
        {res.error}
      </ErrorLine>
    )
  if (busy && !hits.length) return <Spinner className="mx-auto mt-4" label={t('search.searching')} />
  if (!hits.length) return <EmptyState compact className="mt-6" icon={<Search />} title={t('search.empty', { q: q.trim() })} />
  return (
    <ScrollArea className="min-h-0 flex-1">
      <div role="list" aria-label={t('note.search_results')} className="flex flex-col gap-0.5 px-2 py-2">
        {hits.map((h) => (
          <button
            key={h.ref}
            type="button"
            role="listitem"
            data-note-hit={h.ref}
            onClick={() => {
              const r = fromTarget(h.route)
              if (r) go(r)
            }}
            className="flex w-full cursor-default flex-col items-start gap-0.5 rounded-md px-2 py-1.5 text-left hover:bg-hover"
          >
            <span className="flex w-full min-w-0 items-center gap-1.5 text-sub text-ink">
              <FileText className="size-4 shrink-0 text-ink2" />
              <span className="truncate">{h.title}</span>
            </span>
            {h.context ? <span className="w-full truncate pl-6 text-min text-ink2">{h.context}</span> : null}
            <span className="line-clamp-2 w-full pl-6 text-meta text-ink2">{h.snippet}</span>
          </button>
        ))}
      </div>
    </ScrollArea>
  )
}
