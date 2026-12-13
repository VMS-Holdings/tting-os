import { EmptyState, MarkedFigure, Markdown, PageHeader, ScrollArea, SidebarItem, SidebarSection } from '@tting-os/ui'
import { BookOpen } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import { type MsgKey, t, useT } from '../../i18n'
import { go, type ScreenProps } from '../../shell/nav'
import { guides, linkSlug, shotOf } from './docs-data'

const groupLabel = (g: string) => (/^[a-z]+$/.test(g) ? t(`docs.group_${g}` as MsgKey) : g)

// 앱 내장 가이드: 왼쪽 무리별 목록, 오른쪽 본문 + 마크 그림
export default function DocsScreen({ route }: ScreenProps) {
  const t = useT()
  const GUIDES = guides()
  const slug = route.doc ?? GUIDES[0]?.slug
  const guide = GUIDES.find((g) => g.slug === slug)
  const groups = React.useMemo(() => {
    const m = new Map<string, typeof GUIDES>()
    for (const g of GUIDES) m.set(g.group, [...(m.get(g.group) ?? []), g])
    return [...m.entries()]
  }, [GUIDES])
  const scroller = React.useRef<HTMLDivElement>(null)
  React.useEffect(() => {
    scroller.current?.scrollTo({ top: 0 })
  }, [slug])

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('docs.title')}
        description={t('docs.description', { n: GUIDES.length })}
      />
      <div className="flex min-h-0 flex-1">
        <nav aria-label={t('docs.title')} className="w-pane-xs shrink-0 overflow-y-auto border-r border-line px-2 py-2">
          {groups.map(([group, list]) => (
            <SidebarSection key={group} title={groupLabel(group)}>
              {list.map((g) => (
                <SidebarItem key={g.slug} active={g.slug === slug} onClick={() => go({ screen: 'docs', doc: g.slug })}>
                  {g.title}
                </SidebarItem>
              ))}
            </SidebarSection>
          ))}
        </nav>
        <ScrollArea className="flex-1" viewportRef={scroller}>
          {guide ? (
            <article className="mx-auto max-w-page-read px-8 py-6">
              <div className="mb-1 text-meta text-ink2">{groupLabel(guide.group)}</div>
              <h2 className="text-body font-semibold text-ink">{guide.title}</h2>
              <p className="mt-1 mb-5 text-sub text-ink2">{guide.summary}</p>
              <Markdown
                onLink={(href) => {
                  const s = linkSlug(href)
                  if (s) go({ screen: 'docs', doc: s })
                  else if (/^https?:/.test(href)) void openUrl(href)
                }}
                renderImage={(src, alt) => {
                  const shot = shotOf(guide.slug, src)
                  if (!shot) return null
                  return shot.marks ? (
                    <MarkedFigure src={shot.url} alt={alt} width={shot.marks.width} height={shot.marks.height} marks={shot.marks.marks} />
                  ) : (
                    <img src={shot.url} alt={alt} className="my-3 w-full rounded-md border border-line" />
                  )
                }}
              >
                {guide.body}
              </Markdown>
            </article>
          ) : (
            <EmptyState icon={<BookOpen />} title={t('docs.not_found')} />
          )}
        </ScrollArea>
      </div>
    </div>
  )
}
