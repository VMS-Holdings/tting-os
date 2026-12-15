// ⌘K 검색 창: app.search + knowledge.search 를 함께 불러 섹션별로 보여 준다
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, ErrorLine, KindDot, Kbd, Spinner } from '@tting-os/ui'
import {
  BookOpen,
  CalendarCheck,
  CalendarDays,
  CircleHelp,
  FileText,
  KanbanSquare,
  ListChecks,
  Mail,
  MessageSquare,
  MessagesSquare,
  NotebookPen,
  Play,
  Puzzle,
  Settings,
  StickyNote,
  Store,
  Users,
  Waypoints,
  Zap,
} from 'lucide-react'
import * as React from 'react'
import type { KnowledgeHit, SearchHit, SearchSection } from '../../api-types'
import { inAllLanguages, type MsgKey, useT } from '../../i18n'
import { refLabel } from '../../parts/task-source'
import { useLatest } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { fromTarget, go, type Route } from '../../shell/nav'
import { type Jump, JUMPS, matchJumps } from './jumps'

const ESC_KEY = 'Esc'
const SEARCH_DELAY_MS = 250

type Results = Record<SearchSection, SearchHit[]> & { knowledgeHits: KnowledgeHit[] }

const GROUPS: { id: SearchSection; label: MsgKey; icon: React.ReactNode }[] = [
  { id: 'knowledge', label: 'search.group_knowledge', icon: <Waypoints /> },
  { id: 'tasks', label: 'search.group_tasks', icon: <KanbanSquare /> },
  { id: 'runs', label: 'search.group_runs', icon: <Play /> },
  { id: 'chats', label: 'search.group_chats', icon: <MessagesSquare /> },
  { id: 'days', label: 'search.group_days', icon: <CalendarDays /> },
  { id: 'memos', label: 'search.group_memos', icon: <StickyNote /> },
  { id: 'pages', label: 'search.group_pages', icon: <FileText /> },
]

const ICONS: Record<string, React.ReactNode> = {
  today: <CalendarCheck />,
  board: <KanbanSquare />,
  chatting: <MessagesSquare />,
  chats: <MessageSquare />,
  note: <NotebookPen />,
  tasks: <ListChecks />,
  mail: <Mail />,
  people: <Users />,
  graph: <Waypoints />,
  trigger: <Zap />,
  market: <Store />,
  plugins: <Puzzle />,
  docs: <BookOpen />,
  help: <CircleHelp />,
  settings: <Settings />,
}

const iconOf = (j: Jump) => (j.group === 'settings' ? <Settings /> : (ICONS[j.id] ?? <Puzzle />))

function metaOf(section: SearchSection, h: SearchHit): React.ReactNode {
  if (section === 'tasks' || section === 'memos') return refLabel(h.ref) ? <span className="font-mono">{h.ref}</span> : null
  return h.context ? <span className="truncate">{h.context}</span> : undefined
}

export default function SearchDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const query = useDebounced(q.trim(), SEARCH_DELAY_MS)
  const app = useLatest('app.search', { q: query }, { active: open, skip: !query })
  const kn = useLatest('knowledge.search', { q: query, limit: 6, semantic: true }, { active: open, skip: !query })
  const busy = !!q.trim() && (q.trim() !== query || app.loading || kn.loading)
  const error = app.error ?? kn.error
  const preparing = !!(app.data?.preparing || kn.data?.preparing)
  const s = app.data?.sections
  const res: Results | null =
    query && (app.data || kn.data)
      ? {
          knowledge: [],
          tasks: s?.tasks ?? [],
          runs: s?.runs ?? [],
          chats: s?.chats ?? [],
          days: s?.days ?? [],
          memos: s?.memos ?? [],
          pages: s?.pages ?? [],
          knowledgeHits: kn.data?.items ?? [],
        }
      : null

  React.useEffect(() => {
    if (!open) setQ('')
  }, [open])

  const open_ = (r: Route | null) => {
    if (!r) return
    onOpenChange(false)
    go(r)
  }

  const plugins = useLatest('plugins.list', {}, { active: open, scopes: ['plugins'] }).data?.items
  const jumps = React.useMemo(() => {
    const own = (plugins ?? [])
      .filter((p) => !p.builtin && p.enabled && p.ui && p.menu)
      .map((p): Jump => ({ id: `plugin:${p.id}`, route: { screen: 'plugin', key: p.id }, text: p.menu?.label ?? p.name, group: 'screen' }))
    return matchJumps([...JUMPS, ...own], q, inAllLanguages)
  }, [plugins, q])

  const total = res ? res.knowledgeHits.length + GROUPS.reduce((n, g) => n + (g.id === 'knowledge' ? 0 : res[g.id].length), 0) : 0

  return (
    <CommandDialog open={open} onOpenChange={onOpenChange} label={t('search.label')} shouldFilter={false}>
      <CommandInput
        value={q}
        onValueChange={setQ}
        placeholder={t('search.placeholder')}
        trailing={busy ? <Spinner label={t('search.searching')} /> : <Kbd>{ESC_KEY}</Kbd>}
      />
      <CommandList>
        {q.trim() && error && !busy ? (
          <ErrorLine className="px-3 py-2" onRetry={() => (app.reload(), kn.reload())} retryLabel={t('common.retry')}>
            {error}
          </ErrorLine>
        ) : null}
        {(['screen', 'settings'] as const).map((g) => {
          const rows = jumps.filter((j) => j.group === g)
          if (!rows.length) return null
          return (
            <CommandGroup key={g} heading={t(g === 'screen' ? 'search.go_to' : 'shell.nav_settings')}>
              {rows.map((j) => (
                <CommandItem key={j.id} value={`go:${j.id}`} icon={iconOf(j)} meta={j.key ? <Kbd>{j.key}</Kbd> : undefined} onSelect={() => open_(j.route)}>
                  {j.label ? t(j.label) : j.text}
                </CommandItem>
              ))}
            </CommandGroup>
          )
        })}
        {!q.trim() ? null : res && total === 0 && !jumps.length && !busy && !error ? (
          <CommandEmpty>{t('search.empty', { q: q.trim() })}</CommandEmpty>
        ) : res ? (
          GROUPS.map((g) => {
            if (g.id === 'knowledge') {
              if (!res.knowledgeHits.length) return null
              return (
                <CommandGroup key={g.id} heading={`${t(g.label)} · ${res.knowledgeHits.length}`}>
                  {res.knowledgeHits.map((k) => (
                    <CommandItem
                      key={k.key}
                      value={`k:${k.key}`}
                      icon={<span className="inline-flex size-4 shrink-0 items-center justify-center"><KindDot type={k.type} /></span>}
                      hint={k.snippet}
                      meta={<span className="font-mono text-min">{k.type}</span>}
                      onSelect={() => open_({ screen: 'graph', key: k.key })}
                    >
                      {k.title}
                    </CommandItem>
                  ))}
                </CommandGroup>
              )
            }
            const hits = res[g.id]
            if (!hits.length) return null
            return (
              <CommandGroup key={g.id} heading={`${t(g.label)} · ${hits.length}`}>
                {hits.map((h, i) => (
                  <CommandItem
                    key={`${g.id}:${h.ref}:${i}`}
                    value={`${g.id}:${h.ref}:${i}`}
                    icon={g.icon}
                    hint={h.snippet}
                    meta={metaOf(g.id, h)}
                    onSelect={() => open_(fromTarget(h.route))}
                  >
                    {h.title}
                  </CommandItem>
                ))}
              </CommandGroup>
            )
          })
        ) : null}
      </CommandList>
      <div className="flex h-8 items-center border-t border-line px-3 text-min text-ink2">{preparing ? t('search.preparing') : t('search.hint')}</div>
    </CommandDialog>
  )
}
