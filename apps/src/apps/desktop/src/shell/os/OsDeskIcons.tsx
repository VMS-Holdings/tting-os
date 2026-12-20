// 바탕화면 아이콘: 바탕화면 폴더(`~/.tting/desktop`)의 파일 · 폴더와 Explorer 에 내준 이 컴퓨터의 폴더. 두 번 누르거나 Enter 로 연다.
import { FileGlyph, FolderGlyph } from '@tting-os/ui'
import { openFile } from '../../screens/disk/ops'
import { useLatest } from '../data'
import { go } from '../nav'

const MAX_ICONS = 10
const TILE = 'flex w-24 flex-col items-center gap-1 rounded-lg p-1.5 text-meta font-medium text-ink hover:bg-hover focus-visible:bg-selected'
const NAME = 'line-clamp-2 max-w-full rounded-sm bg-panel/60 px-1.5 text-center break-words'

interface Icon {
  key: string
  name: string
  dir: boolean
  open: () => void
}

export function OsDeskIcons() {
  const roots = useLatest('disk.roots', {}, { scopes: ['disk'] }).data?.items ?? []
  const desk = roots.find((r) => r.builtin)
  const own = useLatest('disk.list', { root: desk?.path ?? '' }, { skip: !desk, scopes: ['disk'] }).data?.items ?? []
  const icons: Icon[] = [
    ...own
      .filter((e) => !e.hidden)
      .map((e) => ({
        key: `desk:${e.name}`,
        name: e.name,
        dir: e.kind === 'dir',
        open: () => desk && (e.kind === 'dir' ? go({ screen: 'disk', key: desk.path, doc: e.name }) : openFile(desk.path, e.name)),
      })),
    ...roots.filter((r) => !r.builtin).map((r) => ({ key: r.path, name: r.name, dir: true, open: () => go({ screen: 'disk', key: r.path }) })),
  ]
  return (
    <div data-os-icons className="absolute top-4 left-4 flex flex-col gap-1">
      {icons.slice(0, MAX_ICONS).map((i) => (
        <button key={i.key} type="button" data-os-icon={i.name} className={TILE} onDoubleClick={i.open} onKeyDown={(e) => e.key === 'Enter' && i.open()}>
          {i.dir ? <FolderGlyph /> : <FileGlyph />}
          <span className={NAME}>{i.name}</span>
        </button>
      ))}
    </div>
  )
}
