// 한 창에 든 화면들을 겹쳐 두고 고른 것만 보인다. 한 번 연 화면은 가린 채 살려 둔다(쓰던 글과 스크롤이 남게).
import type * as React from 'react'
import type { ScreenId } from '../nav'

interface Props<T extends ScreenId> {
  screens: readonly T[]
  tab: T
  /** 한 번이라도 연 화면만 그린다 */
  opened: ReadonlySet<ScreenId>
  renderScreen: (id: T) => React.ReactNode
}

export function OsScreenStack<T extends ScreenId>({ screens, tab, opened, renderScreen }: Props<T>) {
  return (
    <>
      {screens
        .filter((id) => opened.has(id))
        .map((id) => (
          <div key={id} hidden={tab !== id} className="absolute inset-0">
            {renderScreen(id)}
          </div>
        ))}
    </>
  )
}
