// Apps 화면: 열 수 있는 화면을 바탕화면 위에 격자로 펼친다. 빈 곳을 누르거나 Esc 로 닫는다.
import * as React from 'react'
import { useT } from '../../i18n'
import type { ScreenId } from '../nav'
import { APP_LABEL, LAUNCHER } from './apps'
import { OsAppTile } from './OsAppTile'

export function OsLauncher({ onOpen, onClose }: { onOpen: (id: ScreenId) => void; onClose: () => void }) {
  const t = useT()
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onClose()
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])
  return (
    <div role="dialog" aria-label={t('os.apps')} data-os-launcher className="absolute inset-0 z-10 flex items-center justify-center bg-spotlight backdrop-blur-2xl" onClick={onClose}>
      <div className="grid grid-cols-7 gap-x-6 gap-y-8 max-narrow:grid-cols-4">
        {LAUNCHER.map((id) => (
          <button
            key={id}
            type="button"
            data-testid={`apps-${id}`}
            className="flex w-24 flex-col items-center gap-2 rounded-2xl py-2 text-sub font-medium text-paper hover:bg-hover"
            onClick={() => onOpen(id)}
          >
            <OsAppTile id={id} size="lg" />
            <span className="max-w-full truncate">{t(APP_LABEL[id])}</span>
          </button>
        ))}
      </div>
    </div>
  )
}
