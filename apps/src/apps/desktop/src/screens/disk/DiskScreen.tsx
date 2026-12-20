// Explorer: 사용자가 내준 이 컴퓨터의 폴더를 파일 관리자로 다룬다. 여기 보이는 것은 모두 디스크에 있는 실제 폴더와 파일이다.
// 고르기(누름 · 보조 키 · 화살표), 우클릭 메뉴, 이름 바꾸기, 복사 · 오리기 · 붙이기, 끌어 옮기기, 휴지통으로 옮기기를 한다.
// 있는 것을 덮어쓰지 않고, 지우기는 OS 의 휴지통으로 간다. 파일은 맞는 기본 앱(메모장 · 문서 · 시트 · 슬라이드)이나 OS 의 기본 앱으로 연다.
import { Banner, Button, cn, Crumbs, EmptyState, ErrorLine, FileGlyph, FolderGlyph, IconGrid, IconTile, ListRow, MenuItem, MenuSeparator, PointMenu, ScrollArea, SkeletonList, toast, type Crumb } from '@tting-os/ui'
import { Eye, EyeOff, FolderOpen, FolderPlus, Link2, Unplug, WandSparkles } from 'lucide-react'
import * as React from 'react'
import { fixtureMode, openDisk } from '../../api'
import { DEMO } from '../../fixtures/demoWidgets'
import type { DiskEntry, DiskRoot } from '../../api-types'
import { getLang, useT } from '../../i18n'
import { Screen } from '../../parts/screen'
import { act, useLatest } from '../../shell/data'
import type { ScreenProps } from '../../shell/nav'
import { canOrganize, organize } from './demoOrganize'
import { childDir, freeName, picked, shown, sizeText, stepped, trail, type Pick } from './model'
import { grantFolder, openFile, openRoot, setClip, useClip } from './ops'

/** 끌어 옮기는 것의 자료 종류. 다른 앱에서 끌어 온 것과 가린다 */
const DRAG = 'application/x-tting-os-disk'

interface Drag {
  root: string
  paths: string[]
}

const dragged = (e: React.DragEvent): Drag | null => {
  const raw = e.dataTransfer.getData(DRAG)
  return raw ? (JSON.parse(raw) as Drag) : null
}

export default function DiskScreen({ route, active }: ScreenProps) {
  const t = useT()
  const roots = useLatest('disk.roots', {}, { active, scopes: ['disk'] })
  const projects = useLatest('projects.list', {}, { active, scopes: ['projects'] })
  const items = roots.data?.items
  const root: DiskRoot | undefined = items?.find((r) => r.path === route.key) ?? items?.[0]
  const dir = root && root.path === route.key ? (route.doc ?? '') : ''
  const list = useLatest('disk.list', { root: root?.path ?? '', dir }, { active, skip: !root?.exists, scopes: ['disk'] })
  const clip = useClip()
  const [hidden, setHidden] = React.useState(false)
  const [sel, setSel] = React.useState<ReadonlySet<string>>(() => new Set())
  const [anchor, setAnchor] = React.useState<string | null>(null)
  const [renaming, setRenaming] = React.useState<string | null>(null)
  const [menu, setMenu] = React.useState<{ x: number; y: number } | null>(null)
  const [over, setOver] = React.useState<string | null>(null)
  const [tidying, setTidying] = React.useState(false)
  const tidy = async () => {
    if (!root) return
    setTidying(true)
    const n = await organize(root.path).catch(() => 0)
    setTidying(false)
    if (n) toast(DEMO.organize.done.replace('{n}', String(n)))
  }
  const tidyable = fixtureMode && canOrganize(root?.path, dir)
  const columns = React.useRef(1)
  const grid = React.useRef<HTMLDivElement>(null)
  React.useEffect(() => {
    setSel(new Set())
    setAnchor(null)
    setRenaming(null)
  }, [root?.path, dir])

  const here = list.data?.path
  const entries = React.useMemo(() => (list.data ? shown(list.data.items, hidden) : []), [list.data, hidden])
  const order = React.useMemo(() => entries.map((e) => e.name), [entries])
  const pathOf = (name: string) => childDir(dir, name)
  const chosen = order.filter((n) => sel.has(n))
  const only = chosen.length === 1 ? entries.find((e) => e.name === chosen[0]) : undefined
  const linked = projects.data?.items.flatMap((w) => w.projects).find((p) => p.linked && p.work_dir === here)

  const choose = (name: string, how: Pick) => {
    setSel(picked(order, sel, anchor, name, how))
    if (how !== 'range') setAnchor(name)
  }
  const enter = (e: DiskEntry) => {
    if (!root) return
    if (e.kind === 'dir') openRoot(root, pathOf(e.name))
    else openFile(root.path, pathOf(e.name))
  }
  const reveal = (name?: string) => root && void act(openDisk(root.path, name ? pathOf(name) : dir, 'reveal'))
  const create = async (kind: DiskEntry['kind']) => {
    if (!root || !list.data) return
    const name = freeName(kind === 'dir' ? t('disk.untitled_folder') : t('disk.untitled_file'), list.data.items.map((i) => i.name))
    if (!(await act('disk.create', { root: root.path, dir, name, kind }))) return
    setSel(new Set([name]))
    setAnchor(name)
    setRenaming(name)
  }
  const rename = async (old: string, to: string) => {
    setRenaming(null)
    const name = to.trim()
    if (!root || !name || name === old) return
    if (await act('disk.rename', { root: root.path, path: pathOf(old), name })) setSel(new Set([name]))
  }
  const trash = async () => {
    if (!root || !chosen.length) return
    const done = await act('disk.trash', { root: root.path, paths: chosen.map(pathOf) })
    if (done) toast(t('disk.trashed', { n: done.count }))
  }
  const hold = (cut: boolean) => root && chosen.length && setClip({ root: root.path, paths: chosen.map(pathOf), cut })
  const transfer = async (from: Drag, to: { root: string; dir: string }, copy: boolean) => {
    const done = await act('disk.transfer', { root: from.root, paths: from.paths, to_root: to.root, to_dir: to.dir, copy })
    return !!done
  }
  const paste = async () => {
    if (!root || !clip) return
    if ((await transfer(clip, { root: root.path, dir }, !clip.cut)) && clip.cut) setClip(null)
  }
  const drop = (e: React.DragEvent, to: { root: string; dir: string }) => {
    const from = dragged(e)
    setOver(null)
    if (!from) return
    e.preventDefault()
    e.stopPropagation()
    void transfer(from, to, e.altKey)
  }
  const link = async () => {
    if (!here) return
    const made = await act('projects.create', { name: here.split(/[\\/]/).pop() ?? here, source: 'link', path: here })
    if (made) toast(t('disk.linked', { name: made.name }), { level: 'ok' })
  }
  const revoke = async (r: DiskRoot) => {
    if (await act('disk.revoke', { path: r.path })) toast(t('disk.revoked', { name: r.name }))
  }

  const onKey = (e: React.KeyboardEvent) => {
    if (renaming) return
    const mod = e.metaKey || e.ctrlKey
    const key = e.key.toLowerCase()
    let used = true
    if (e.key.startsWith('Arrow')) {
      const next = stepped(order, chosen[chosen.length - 1] ?? null, e.key, columns.current)
      if (next) choose(next, e.shiftKey ? 'range' : 'one')
    } else if (e.key === 'Enter' && only) enter(only)
    else if (e.key === 'F2' && only) setRenaming(only.name)
    else if ((e.key === 'Delete' || (mod && e.key === 'Backspace')) && chosen.length) void trash()
    else if (mod && key === 'a') setSel(new Set(order))
    else if (mod && key === 'c') hold(false)
    else if (mod && key === 'x') hold(true)
    else if (mod && key === 'v') void paste()
    else if (mod && e.shiftKey && key === 'n') void create('dir')
    else if (e.key === 'Escape') setSel(new Set())
    else used = false
    if (used) {
      e.preventDefault()
      e.stopPropagation()
    }
  }

  const addButton = (
    <Button onClick={() => void grantFolder()} data-testid="disk-add">
      <FolderPlus />
      {t('disk.add')}
    </Button>
  )
  if (items && !items.length)
    return (
      <Screen title={t('shell.view_explorer')}>
        <EmptyState className="h-full" icon={<FolderOpen />} title={t('disk.none_title')} description={t('disk.none_desc')} action={addButton} />
      </Screen>
    )

  const crumbs: Crumb[] = root
    ? [{ key: '', label: root.builtin ? t('os.desktop') : root.name, onClick: () => openRoot(root) }, ...trail(dir).map((c) => ({ key: c.dir, label: c.name, onClick: () => openRoot(root, c.dir) }))]
    : []
  const date = new Intl.DateTimeFormat(getLang(), { dateStyle: 'medium' })
  const sub = (e: DiskEntry) => (e.kind === 'dir' ? date.format(e.modified_ms) : sizeText(e.size, getLang()))
  const cutNames = clip?.cut && clip.root === root?.path ? new Set(clip.paths) : null

  return (
    <Screen
      title={t('shell.view_explorer')}
      lead={root ? <Crumbs aria-label={t('explorer.path')} moreLabel={t('explorer.path_more')} items={crumbs} /> : undefined}
      actions={
        <>
          <Button variant="ghost" aria-pressed={hidden} onClick={() => setHidden((v) => !v)} data-testid="disk-hidden">
            {hidden ? <Eye /> : <EyeOff />}
            {t('disk.hidden')}
          </Button>
          {tidying ? (
            <span className="flex items-center gap-1.5 rounded-full bg-accent-soft px-3 py-1 text-sub font-medium text-ink" data-testid="disk-tidying">
              <WandSparkles className="size-4 animate-pulse text-accent" />
              {DEMO.organize.running}
            </span>
          ) : null}
          {here && !linked ? (
            <Button variant="ghost" onClick={() => void link()} data-testid="disk-link">
              <Link2 />
              {t('disk.link')}
            </Button>
          ) : null}
          {here ? (
            <Button onClick={() => void create('dir')} data-testid="disk-new-folder">
              <FolderPlus />
              {t('explorer.new_folder')}
            </Button>
          ) : null}
        </>
      }
    >
      <div className="flex min-h-0 flex-1">
        <aside data-testid="disk-roots" className="flex w-pane-xs shrink-0 flex-col border-r border-line">
          <ScrollArea className="flex-1">
            <div className="flex flex-col gap-px p-2">
              <h2 className="px-2 py-1 text-meta font-semibold text-ink2">{t('disk.roots')}</h2>
              {roots.error ? (
                <ErrorLine onRetry={roots.reload} retryLabel={t('common.retry')}>
                  {roots.error}
                </ErrorLine>
              ) : null}
              {!items && !roots.error ? <SkeletonList rows={3} /> : null}
              {items?.map((r) => (
                <ListRow
                  key={r.path}
                  size="sm"
                  data-over={over === `root:${r.path}` || undefined}
                  className="data-over:bg-accent-soft"
                  selected={r.path === root?.path}
                  leading={<FolderGlyph small />}
                  title={r.builtin ? t('os.desktop') : r.name}
                  subtitle={<span className="truncate">{r.exists ? r.path : t('disk.gone')}</span>}
                  actions={
                    r.builtin ? undefined : (
                      <Button size="sm" variant="ghost" aria-label={t('disk.revoke', { name: r.name })} onClick={() => void revoke(r)}>
                        <Unplug />
                      </Button>
                    )
                  }
                  onClick={() => openRoot(r)}
                  onDragOver={(e) => (e.preventDefault(), setOver(`root:${r.path}`))}
                  onDragLeave={() => setOver(null)}
                  onDrop={(e) => drop(e, { root: r.path, dir: '' })}
                />
              ))}
              <Button variant="ghost" className="mt-1 justify-start" onClick={() => void grantFolder()} data-testid="disk-add">
                <FolderPlus />
                {t('disk.add')}
              </Button>
            </div>
          </ScrollArea>
        </aside>
        <div className="flex min-w-0 flex-1 flex-col">
          {linked ? (
            <Banner tone="info" className="m-2">
              {t('disk.linked_note', { name: linked.name })}
            </Banner>
          ) : null}
          {root && !root.exists ? <EmptyState className="h-full" icon={<FolderOpen />} title={t('disk.gone')} description={root.path} /> : null}
          {list.error ? (
            <ErrorLine className="p-4" onRetry={list.reload} retryLabel={t('common.retry')}>
              {list.error}
            </ErrorLine>
          ) : null}
          {root?.exists && !list.data && !list.error ? <SkeletonList className="px-screen-x py-4" rows={6} /> : null}
          {list.data && root ? (
            <ScrollArea className="flex-1">
              <div
                ref={grid}
                tabIndex={0}
                data-testid="disk-pane"
                aria-label={root.name}
                className="min-h-full outline-none"
                onKeyDown={onKey}
                onClick={(e) => e.target === e.currentTarget && setSel(new Set())}
                onContextMenu={(e) => {
                  e.preventDefault()
                  if (!(e.target as HTMLElement).closest('[data-entry]')) setSel(new Set())
                  setMenu({ x: e.clientX, y: e.clientY })
                }}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => drop(e, { root: root.path, dir })}
              >
                {entries.length ? (
                  <IconGrid data-testid="disk-entries" className="px-4 py-3">
                    {(cols) => {
                      columns.current = cols
                      return entries.map((e) => (
                        <IconTile
                          key={e.name}
                          data-entry={e.name}
                          data-kind={e.kind}
                          draggable={renaming !== e.name}
                          className={cn(cutNames?.has(pathOf(e.name)) && 'opacity-50')}
                          glyph={e.kind === 'dir' ? <FolderGlyph /> : <FileGlyph />}
                          label={
                            renaming === e.name ? (
                              <input
                                autoFocus
                                aria-label={t('explorer.menu_rename')}
                                defaultValue={e.name}
                                className="w-full rounded-sm bg-panel px-1 text-center text-meta text-ink ring-2 ring-ring outline-none"
                                onFocus={(f) => f.currentTarget.setSelectionRange(0, e.kind === 'file' && e.name.lastIndexOf('.') > 0 ? e.name.lastIndexOf('.') : e.name.length)}
                                onBlur={(f) => void rename(e.name, f.currentTarget.value)}
                                onKeyDown={(k) => {
                                  k.stopPropagation()
                                  if (k.key === 'Enter') k.currentTarget.blur()
                                  else if (k.key === 'Escape') setRenaming(null)
                                }}
                                onClick={(c) => c.stopPropagation()}
                                onDoubleClick={(c) => c.stopPropagation()}
                              />
                            ) : (
                              e.name
                            )
                          }
                          sub={sub(e)}
                          selected={sel.has(e.name)}
                          over={over === e.name}
                          onClick={(c) => (grid.current?.focus(), choose(e.name, c.shiftKey ? 'range' : c.metaKey || c.ctrlKey ? 'toggle' : 'one'))}
                          onDoubleClick={() => enter(e)}
                          onContextMenu={() => !sel.has(e.name) && choose(e.name, 'one')}
                          onDragStart={(d) => {
                            const names = sel.has(e.name) ? chosen : [e.name]
                            d.dataTransfer.setData(DRAG, JSON.stringify({ root: root.path, paths: names.map(pathOf) } satisfies Drag))
                            d.dataTransfer.effectAllowed = 'copyMove'
                          }}
                          onDragOver={e.kind === 'dir' ? (d) => (d.preventDefault(), d.stopPropagation(), setOver(e.name)) : undefined}
                          onDragLeave={e.kind === 'dir' ? () => setOver(null) : undefined}
                          onDrop={e.kind === 'dir' ? (d) => drop(d, { root: root.path, dir: pathOf(e.name) }) : undefined}
                        />
                      ))
                    }}
                  </IconGrid>
                ) : (
                  <EmptyState className="h-full" icon={<FolderOpen />} title={t('disk.empty')} />
                )}
                {list.data.more ? <p className="px-4 pb-3 text-meta text-ink2">{t('disk.more')}</p> : null}
              </div>
            </ScrollArea>
          ) : null}
        </div>
      </div>
      {menu ? (
        <PointMenu at={menu} onClose={() => setMenu(null)} data-testid="disk-menu">
          {only ? <MenuItem onSelect={() => enter(only)}>{t('common.open')}</MenuItem> : null}
          {chosen.length <= 1 ? <MenuItem onSelect={() => reveal(only?.name)}>{t('explorer.menu_reveal')}</MenuItem> : null}
          {only ? (
            <MenuItem shortcut="F2" onSelect={() => window.setTimeout(() => setRenaming(only.name))}>
              {t('explorer.menu_rename')}
            </MenuItem>
          ) : null}
          <MenuSeparator />
          {chosen.length ? (
            <>
              <MenuItem shortcut="⌘C" onSelect={() => hold(false)}>
                {t('disk.copy')}
              </MenuItem>
              <MenuItem shortcut="⌘X" onSelect={() => hold(true)}>
                {t('disk.cut')}
              </MenuItem>
            </>
          ) : null}
          {tidyable && !chosen.length ? (
            <>
              <MenuItem data-testid="disk-tidy" onSelect={() => window.setTimeout(() => void tidy())}>
                <WandSparkles />
                {DEMO.organize.action}
              </MenuItem>
              <MenuSeparator />
            </>
          ) : null}
          <MenuItem shortcut="⌘V" disabled={!clip} onSelect={() => void paste()}>
            {t('disk.paste')}
          </MenuItem>
          <MenuSeparator />
          <MenuItem shortcut="⇧⌘N" onSelect={() => window.setTimeout(() => void create('dir'))}>
            {t('explorer.new_folder')}
          </MenuItem>
          <MenuItem onSelect={() => window.setTimeout(() => void create('file'))}>{t('disk.new_file')}</MenuItem>
          {chosen.length ? (
            <>
              <MenuSeparator />
              <MenuItem danger shortcut="⌘⌫" onSelect={() => void trash()}>
                {t('disk.trash')}
              </MenuItem>
            </>
          ) : null}
        </PointMenu>
      ) : null}
    </Screen>
  )
}
