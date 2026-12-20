// 바탕화면 셸의 Dock. 창마다 아이콘 하나, 맨 끝은 Apps 화면이다. 열린 창에는 점이 붙는다.
import { cn, Tooltip } from '@tting-os/ui'
import { LayoutGrid } from 'lucide-react'
import { useT } from '../../i18n'
import type { ScreenId } from '../nav'
import { APP_LABEL, DOCK } from './apps'
import { OsAppTile } from './OsAppTile'

interface Props {
  open: ReadonlySet<ScreenId>
  counts: Partial<Record<ScreenId, number>>
  onOpen: (id: ScreenId) => void
  onApps: () => void
}

const ITEM = 'relative flex origin-bottom flex-col items-center rounded-xl transition-transform duration-150 hover:-translate-y-1 hover:scale-115 motion-reduce:transform-none'

const TILE = 'flex size-12 items-center justify-center rounded-xl bg-linear-to-b text-paper shadow-card [&_svg]:size-6'
const DOT = 'absolute -bottom-1.5 size-1 rounded-full bg-ink2'

export function OsDock({ open, counts, onOpen, onApps }: Props) {
  const t = useT()
  return (
    <nav aria-label={t('os.dock')} className="flex shrink-0 justify-center pt-2 pb-2">
      <div className="flex items-center gap-2 rounded-3xl bg-panel/55 px-2.5 py-2 shadow-window ring-1 ring-line backdrop-blur-2xl backdrop-saturate-150">
        {DOCK.map((id) => {
          const count = counts[id] ?? 0
          return (
            <Tooltip key={id} content={t(APP_LABEL[id])} side="top">
              <button type="button" data-testid={`dock-${id}`} aria-label={t(APP_LABEL[id])} className={ITEM} onClick={() => onOpen(id)}>
                <OsAppTile id={id} />
                {count ? <span className="absolute -top-1 -right-1 rounded-full bg-danger px-1.5 text-min font-semibold text-paper shadow-card">{count}</span> : null}
                {open.has(id) ? <span aria-hidden className={DOT} /> : null}
              </button>
            </Tooltip>
          )
        })}
        <span aria-hidden className="mx-1 h-10 w-px bg-line" />
        <Tooltip content={t('os.apps')} side="top">
          <button type="button" data-testid="dock-apps" aria-label={t('os.apps')} className={ITEM} onClick={onApps}>
            <span aria-hidden className={cn(TILE, 'from-app-slate/75 to-app-slate')}>
              <LayoutGrid />
            </span>
          </button>
        </Tooltip>
      </div>
    </nav>
  )
}
