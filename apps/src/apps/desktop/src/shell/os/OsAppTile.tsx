// 앱 아이콘 하나: 색 바탕 위의 흰 그림. Dock 과 Apps 화면이 같이 쓴다.
import { cn } from '@tting-os/ui'
import type { ScreenId } from '../nav'
import { APP_ICON, APP_TILE } from './apps'

const SIZE = { md: 'size-12 rounded-xl [&_svg]:size-6', lg: 'size-16 rounded-2xl [&_svg]:size-8' }

export function OsAppTile({ id, size = 'md', className }: { id: ScreenId; size?: keyof typeof SIZE; className?: string }) {
  const Icon = APP_ICON[id]
  return (
    <span aria-hidden className={cn('flex shrink-0 items-center justify-center bg-linear-to-b text-paper shadow-card', APP_TILE[id], SIZE[size], className)}>
      <Icon />
    </span>
  )
}
