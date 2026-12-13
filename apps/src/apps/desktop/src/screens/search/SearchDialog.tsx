// ⌘K 검색 창: app.search + knowledge.search 를 함께 불러 섹션별로 보여 준다
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, KindDot, Kbd, Spinner } from '@tting-os/ui'
import {
  BookOpen,
  CalendarCheck,
  CalendarDays,
  CircleHelp,
  KanbanSquare,
  MessagesSquare,
  NotebookPen,
  Play,
  Settings,
  StickyNote,
  Users,
  Waypoints,
  Zap,
} from 'lucide-react'
import * as React from 'react'
import { call } from '../../api'
import type { KnowledgeHit, SearchHit, SearchSection } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { fromTarget, go, type Route } from '../../shell/nav'

const ESC_KEY = 'Esc'

type Results = Record<SearchSection, SearchHit[]> & { knowledgeHits: KnowledgeHit[] }

const GROUPS: { id: SearchSection; label: MsgKey; icon: React.ReactNode }[] = [
  { id: 'knowledge', label: 'search.group_knowledge', icon: <Waypoints /> },
  { id: 'tasks', label: 'search.group_tasks', icon: <KanbanSquare /> },
  { id: 'runs', label: 'search.group_runs', icon: <Play /> },
  { id: 'chats', label: 'search.group_chats', icon: <MessagesSquare /> },
  { id: 'days', label: 'search.group_days', icon: <CalendarDays /> },
  { id: 'memos', label: 'search.group_memos', icon: <StickyNote /> },
]

const JUMPS: { route: Route; label: MsgKey; icon: React.ReactNode; key?: string }[] = [
  { route: { screen: 'today' }, label: 'shell.nav_today', icon: <CalendarCheck />, key: '1' },
  { route: { screen: 'tasks' }, label: 'shell.nav_tasks', icon: <KanbanSquare />, key: '2' },
  { route: { screen: 'notes' }, label: 'shell.nav_notes', icon: <NotebookPen />, key: '3' },
  { route: { screen: 'rooms' }, label: 'shell.nav_rooms', icon: <MessagesSquare />, key: '4' },
  { route: { screen: 'graph' }, label: 'shell.nav_graph', icon: <Waypoints />, key: '5' },
  { route: { screen: 'trigger' }, label: 'shell.nav_trigger', icon: <Zap />, key: '6' },
  { route: { screen: 'members' }, label: 'shell.nav_members', icon: <Users />, key: '7' },
  { route: { screen: 'memo' }, label: 'shell.nav_memo', icon: <StickyNote /> },
  { route: { screen: 'docs' }, label: 'shell.nav_docs', icon: <BookOpen /> },
  { route: { screen: 'help' }, label: 'shell.nav_help', icon: <CircleHelp />, key: '⌘/' },
  { route: { screen: 'settings' }, label: 'shell.nav_settings', icon: <Settings />, key: '⌘,' },
]

export default function SearchDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const [res, setRes] = React.useState<Results | null>(null)
  const [busy, setBusy] = React.useState(false)

  React.useEffect(() => {
    if (!open) setQ('')
  }, [open])

  // 250ms 디바운스, 두 RPC 를 나란히
  React.useEffect(() => {
    const query = q.trim()
    if (!query) {
      setRes(null)
      setBusy(false)
      return
    }
    setBusy(true)
    let alive = true
    const h = setTimeout(() => {
      Promise.all([
        call('app.search', { q: query }).catch(() => null),
        call('knowledge.search', { q: query, limit: 6, semantic: true }).catch(() => null),
      ]).then(([app, kn]) => {
        if (!alive) return
        const s = app?.sections
        setRes({
          knowledge: [],
          tasks: s?.tasks ?? [],
          runs: s?.runs ?? [],
          chats: s?.chats ?? [],
          days: s?.days ?? [],
          memos: s?.memos ?? [],
          knowledgeHits: kn?.items ?? [],
        })
        setBusy(false)
      })
    }, 250)
    return () => {
      alive = false
      clearTimeout(h)
    }
  }, [q])

  const open_ = (r: Route | null) => {
    if (!r) return
    onOpenChange(false)
    go(r)
  }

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
        {!q.trim() ? (
          <CommandGroup heading={t('search.go_to')}>
            {JUMPS.map((j) => (
              <CommandItem key={j.label} value={j.label} icon={j.icon} meta={j.key ? <Kbd>{j.key}</Kbd> : undefined} onSelect={() => open_(j.route)}>
                {t(j.label)}
              </CommandItem>
            ))}
          </CommandGroup>
        ) : res && total === 0 && !busy ? (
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
                    meta={g.id === 'tasks' || g.id === 'memos' ? <span className="font-mono">{h.ref}</span> : undefined}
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
      <div className="flex h-8 items-center border-t border-line px-3 text-min text-ink2">{t('search.hint')}</div>
    </CommandDialog>
  )
}
