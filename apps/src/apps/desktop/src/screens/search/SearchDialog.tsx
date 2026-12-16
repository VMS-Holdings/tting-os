// ⌘K 검색 창: app.search(글) · app.find(이름) · knowledge.search 를 함께 불러 섹션별로 보여 준다. 플러그인은 화면과 같은 목록에서 찾는다
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, ErrorLine, KindDot, Kbd, Spinner } from '@tting-os/ui'
import {
  BookOpen,
  CalendarCheck,
  CalendarClock,
  CalendarDays,
  CircleHelp,
  FileText,
  Folder,
  FolderGit2,
  KanbanSquare,
  ListChecks,
  Mail,
  MessageSquare,
  MessagesSquare,
  NotebookPen,
  Play,
  Puzzle,
  Repeat,
  Settings,
  StickyNote,
  Store,
  Users,
  WandSparkles,
  Waypoints,
  Zap,
} from 'lucide-react'
import * as React from 'react'
import type { FoundHit, FoundSection, KnowledgeHit, SearchSection } from '../../api-types'
import { ago, inAllLanguages, type MsgKey, t, useT } from '../../i18n'
import { refLabel } from '../../parts/task-source'
import { useLatest } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { fromTarget, go, type Route } from '../../shell/nav'
import { matchEntry, mergeEntries } from '../plugins/model'
import { type Jump, JUMPS, matchJumps } from './jumps'

const ESC_KEY = 'Esc'
const SEARCH_DELAY_MS = 250

type GroupId = SearchSection | FoundSection | 'plugins'
type Results = Partial<Record<GroupId, FoundHit[]>> & { knowledgeHits: KnowledgeHit[] }

/** 이름으로 찾는 짧은 묶음을 글에서 찾는 긴 묶음보다 앞에 둔다 */
const GROUPS: { id: GroupId; label: MsgKey; icon: React.ReactNode }[] = [
  { id: 'knowledge', label: 'search.group_knowledge', icon: <Waypoints /> },
  { id: 'tasks', label: 'search.group_tasks', icon: <KanbanSquare /> },
  { id: 'folders', label: 'shell.view_explorer', icon: <Folder /> },
  { id: 'people', label: 'shell.nav_people', icon: <Users /> },
  { id: 'mails', label: 'shell.nav_mail', icon: <Mail /> },
  { id: 'automations', label: 'shell.nav_trigger', icon: <Zap /> },
  { id: 'plugins', label: 'shell.nav_plugins', icon: <Puzzle /> },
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
  explorer: <Folder />,
  note: <NotebookPen />,
  tasks: <ListChecks />,
  mail: <Mail />,
  people: <Users />,
  graph: <Waypoints />,
  trigger: <Zap />,
  schedules: <CalendarClock />,
  loops: <Repeat />,
  market: <Store />,
  plugins: <Puzzle />,
  skills: <WandSparkles />,
  docs: <BookOpen />,
  help: <CircleHelp />,
  settings: <Settings />,
}

const iconOf = (j: Jump) => (j.group === 'settings' ? <Settings /> : (ICONS[j.id] ?? <Puzzle />))

const AUTOMATION: Partial<Record<NonNullable<FoundHit['kind']>, MsgKey>> = { watch: 'trigger.watches', schedule: 'batch.schedules', job: 'batch.jobs' }

function metaOf(section: GroupId, h: FoundHit): React.ReactNode {
  if (section === 'tasks' || section === 'memos') return refLabel(h.ref) ? <span className="font-mono">{h.ref}</span> : null
  if (h.at) return ago(h.at)
  const kind = h.kind && AUTOMATION[h.kind]
  if (kind) return t(kind)
  return h.context ? <span className="truncate">{h.context}</span> : undefined
}

export default function SearchDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const query = useDebounced(q.trim(), SEARCH_DELAY_MS)
  const app = useLatest('app.search', { q: query }, { active: open, skip: !query })
  const kn = useLatest('knowledge.search', { q: query, limit: 6, semantic: true }, { active: open, skip: !query })
  const found = useLatest('app.find', { q: query }, { active: open, skip: !query })
  const catalog = useLatest('plugins.catalog', {}, { active: open, skip: !query, scopes: ['plugins'] }).data
  const plugins = useLatest('plugins.list', {}, { active: open, scopes: ['plugins'] }).data?.items
  const busy = !!q.trim() && (q.trim() !== query || app.loading || kn.loading || found.loading)
  const error = app.error ?? found.error ?? kn.error
  const preparing = !!(app.data?.preparing || kn.data?.preparing)
  const res: Results | null =
    query && (app.data || kn.data || found.data)
      ? {
          ...app.data?.sections,
          ...found.data?.sections,
          plugins: mergeEntries(plugins ?? [], catalog)
            .filter((e) => matchEntry(e, query))
            .map((e) => ({ ref: e.id, title: e.name, snippet: e.description, route: { screen: 'plugins', key: e.id } })),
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

  const jumps = React.useMemo(() => {
    const own = (plugins ?? [])
      .filter((p) => !p.builtin && p.enabled && p.ui && p.menu)
      .map((p): Jump => ({ id: `plugin:${p.id}`, route: { screen: 'plugin', key: p.id }, text: p.menu?.label ?? p.name, group: 'screen' }))
    return matchJumps([...JUMPS, ...own], q, inAllLanguages)
  }, [plugins, q])

  const total = res ? res.knowledgeHits.length + GROUPS.reduce((n, g) => n + (g.id === 'knowledge' ? 0 : (res[g.id]?.length ?? 0)), 0) : 0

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
          <ErrorLine className="px-3 py-2" onRetry={() => (app.reload(), found.reload(), kn.reload())} retryLabel={t('common.retry')}>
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
            if (!hits?.length) return null
            return (
              <CommandGroup key={g.id} heading={`${t(g.label)} · ${hits.length}`}>
                {hits.map((h, i) => (
                  <CommandItem
                    key={`${g.id}:${h.ref}:${i}`}
                    value={`${g.id}:${h.ref}:${i}`}
                    icon={h.kind === 'project' ? <FolderGit2 /> : g.icon}
                    hint={h.snippet}
                    meta={metaOf(g.id, h)}
                    onSelect={() => open_(fromTarget(h.route))}
                  >
                    {h.title || (g.id === 'mails' ? t('mail.no_subject') : h.ref)}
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
