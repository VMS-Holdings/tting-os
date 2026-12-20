// 바탕화면 셸의 메뉴 막대: 앱 · 파일 · 보기 · 이동 · 창 · 도움말 메뉴와 끌기 영역. 오른쪽은 앱 전체에 걸친 것과 시계 자리다.
import { cn, IconButton, Menu, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from '@tting-os/ui'
import { Check, ChevronLeft, ChevronRight } from 'lucide-react'
import * as React from 'react'
import { getLang, useT } from '../../i18n'
import { shellAction } from '../actions'
import { back, forward, go, type ScreenId, useCanMove } from '../nav'
import { APP_LABEL, LAUNCHER } from './apps'
import { DEMO } from '../../fixtures/demoWidgets'
import { hideAllWins, setShellMode, toggleWidget, useOs, WIDGET_IDS, type WidgetId } from './store'

const TICK_MS = 20_000

function Clock() {
  const [now, setNow] = React.useState(() => new Date())
  React.useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), TICK_MS)
    return () => window.clearInterval(id)
  }, [])
  const text = new Intl.DateTimeFormat(getLang(), { month: 'short', day: 'numeric', weekday: 'short', hour: '2-digit', minute: '2-digit' }).format(now)
  return <span className="px-2 text-sub text-ink tabular-nums">{text}</span>
}

function BarMenu({ label, strong, testid, children }: { label: string; strong?: boolean; testid: string; children: React.ReactNode }) {
  return (
    <Menu>
      <MenuTrigger asChild>
        <button
          type="button"
          data-testid={testid}
          className={cn('no-drag flex h-5.5 cursor-default items-center rounded-md px-2 text-sub text-ink hover:bg-hover data-[state=open]:bg-selected', strong && 'font-bold')}
        >
          {label}
        </button>
      </MenuTrigger>
      <MenuContent align="start" className="min-w-field-sm">
        {children}
      </MenuContent>
    </Menu>
  )
}

interface Props {
  /** macOS 는 창 단추가 왼쪽 위에 겹친다 */
  windowButtons: boolean
  onOpen: (id: ScreenId) => void
  children?: React.ReactNode
}

export function OsMenuBar({ windowButtons, onOpen, children }: Props) {
  const t = useT()
  const can = useCanMove()
  const { wins, widgets } = useOs()
  const widgetLabel: Record<WidgetId, string> = { todo: t('today.todo'), turn: t('today.turn'), agenda: t('today.agenda'), clock: t('os.widget_clock'), chart: t('os.widget_chart'), usage: t('os.widget_usage'), ga: DEMO.ga.title, meeting: DEMO.meeting.title, sync: DEMO.sync.title }
  return (
    <div data-tauri-drag-region data-os-menubar className="app-drag flex h-7 shrink-0 items-center gap-0.5 bg-panel/45 px-2 backdrop-blur-2xl backdrop-saturate-150">
      {windowButtons ? <div data-tauri-drag-region className="w-16 shrink-0" /> : null}
      <BarMenu label={t('common.app.name')} strong testid="os-menu">
        <MenuItem shortcut="⌘," onSelect={() => go({ screen: 'settings' })}>
          {t('shell.nav_settings')}
        </MenuItem>
        <MenuSeparator />
        <MenuItem onSelect={() => setShellMode('classic')}>{t('os.to_classic')}</MenuItem>
      </BarMenu>
      <BarMenu label={t('os.menu_file')} testid="os-menu-file">
        <MenuItem shortcut="N" onSelect={() => shellAction('new_task')}>
          {t('shell.new_task')}
        </MenuItem>
        <MenuItem onSelect={() => shellAction('new_project')}>{t('explorer.new_project')}</MenuItem>
        <MenuSeparator />
        <MenuItem shortcut="⌘K" onSelect={() => shellAction('search')}>
          {t('shell.nav_search')}
        </MenuItem>
      </BarMenu>
      <BarMenu label={t('shell.view.label')} testid="os-menu-view">
        <MenuItem onSelect={hideAllWins}>{t('os.show_desktop')}</MenuItem>
        <MenuSeparator />
        <MenuLabel>{t('os.widgets')}</MenuLabel>
        {WIDGET_IDS.map((id) => (
          <MenuItem key={id} data-testid={`os-widget-toggle-${id}`} onSelect={() => toggleWidget(id)}>
            <Check className={widgets.some((w) => w.id === id) ? '' : 'invisible'} />
            {widgetLabel[id]}
          </MenuItem>
        ))}
      </BarMenu>
      <BarMenu label={t('os.menu_go')} testid="os-menu-go">
        {LAUNCHER.map((id) => (
          <MenuItem key={id} onSelect={() => onOpen(id)}>
            {t(APP_LABEL[id])}
          </MenuItem>
        ))}
      </BarMenu>
      <BarMenu label={t('os.menu_window')} testid="os-menu-window">
        {wins.length ? (
          wins.map((w) => (
            <MenuItem key={w.id} onSelect={() => onOpen(w.id)}>
              {t(APP_LABEL[w.id])}
            </MenuItem>
          ))
        ) : (
          <MenuItem disabled>{t('os.no_windows')}</MenuItem>
        )}
      </BarMenu>
      <BarMenu label={t('shell.nav_help')} testid="os-menu-help">
        <MenuItem shortcut="⌘/" onSelect={() => go({ screen: 'help' })}>
          {t('shell.nav_help')}
        </MenuItem>
      </BarMenu>
      <IconButton label={t('common.action.back')} size="sm" className="no-drag ml-1" disabled={!can.back} onClick={back}>
        <ChevronLeft />
      </IconButton>
      <IconButton label={t('shell.forward')} size="sm" className="no-drag" disabled={!can.forward} onClick={forward}>
        <ChevronRight />
      </IconButton>
      <div data-tauri-drag-region className="h-full flex-1" />
      <div className="no-drag flex shrink-0 items-center gap-1">
        {children}
        <Clock />
      </div>
    </div>
  )
}
