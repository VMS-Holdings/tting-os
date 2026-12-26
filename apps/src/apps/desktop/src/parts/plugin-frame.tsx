// 플러그인 iframe 과 셸 사이의 postMessage 다리. 플러그인은 칸 안만 그리고, 메뉴 · 확인 창 · 끌기 미리보기는 셸이 그린다.
import { AlertDialog, cn, type DragPoint, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, type PaneDrag, pluginTokensCss, remoteDrag, toast } from '@tting-task-manager/ui'
import { FileUp } from 'lucide-react'
import * as React from 'react'
import { call, CallError, dropFile, errorText, failuresOf, inTauri, liveBrowser, openUrl, pluginErrorText, revealPath } from '../api'
import type { DroppedFile, PluginFrameInfo } from '../api-types'
import { type MsgKey, useT } from '../i18n'
import { pushUndo } from '../shell/undo'
import { holdFromFrame } from '../shell/hold'
import { closeTurn } from './closed-turns'
import { deletedWith } from './delete'
import { PLUGIN_TASK, setPluginDrag, useFileDrag } from './plugin-drag'
import type { SlotViewsApi } from './slot-views'
import { FrameLink } from './post-message'
import { eventScope, frameSrc, isShellKey } from '../screens/plugins/model'
import { useSettings } from '../screens/settings/useSettings'
import { isShellAction, onCommand, retryCommand, type ScreenCommand, shellAction } from '../shell/actions'
import { useServerEvent } from '../shell/data'
import { openErrorHelp } from '../shell/error-help'
import { fromTarget, go, taskRoute } from '../shell/nav'
import { useTheme } from '../shell/theme'
import { setFrameTourRect, tourTarget, useTourStep } from '../shell/tour'

const LEVELS = ['info', 'ok', 'warn', 'error'] as const
type Level = (typeof LEVELS)[number]
const LABEL_MAX = 120

type MenuEntry = { id: string; label: string; danger?: boolean; disabled?: boolean } | { separator: true }
type MenuAsk = { seq: unknown; x: number; y: number; items: MenuEntry[] }
type ConfirmAsk = { seq: unknown; title: string; body?: string; confirm: string; danger: boolean; then?: () => void }

const DRAG_OFFSET = 12
/** 셸이 포인터 자리에 그리는 것 (메뉴 기준점 · 끌기 미리보기) */
const at = (x: number, y: number) => (el: HTMLElement | null) => {
  if (!el) return
  el.style.left = `${x}px`
  el.style.top = `${y}px`
}

const clip = (v: unknown, n = LABEL_MAX) => String(v ?? '').slice(0, n)

const MAX_DROP_FILES = 20
/** 칸이 `ready` 를 알린 뒤 `init` 을 받아 첫 화면을 그릴 틈. 그동안은 덮개를 그대로 둔다 */
const COVER_LINGER_MS = 200

/** 명령을 받는 내장 window 보기 */
const COMMAND_VIEWS: Record<ScreenCommand, readonly string[]> = { merge: ['list', 'board'] }

/** 셸이 확인한 뒤에만 보내는 지우기 동작 */
const CONFIRM: Partial<Record<string, MsgKey>> = { 'app.delete': 'tasks.delete_title', 'note.purge': 'note.purge_title', 'note.empty_trash': 'note.empty_trash_title' }

function menuItems(v: unknown): MenuEntry[] {
  if (!Array.isArray(v)) return []
  return v.slice(0, 40).flatMap((x: Record<string, unknown>): MenuEntry[] => {
    if (x?.separator) return [{ separator: true }]
    if (typeof x?.id !== 'string') return []
    return [{ id: x.id, label: clip(x.label), danger: !!x.danger, disabled: !!x.disabled }]
  })
}

const errorCode = (e: unknown) => (e instanceof CallError ? e.code : 'error')

export function PluginFrame({
  info,
  active,
  route,
  context,
  label,
  ownDrops = false,
  slotViews,
  cover,
}: {
  info: PluginFrameInfo
  active: boolean
  route: unknown
  /** 보기 자리에서 셸이 가진 거르기 · 검색 · workspace. 바뀌면 `context` 로 알린다 */
  context?: Record<string, unknown>
  /** 칸 이름 (없으면 플러그인 이름) */
  label?: string
  /** 칸이 Finder 파일 끌기를 스스로 받는다 (내장 window 화면: Note 그림 놓기). 셸 놓을 곳을 띄우지 않는다 */
  ownDrops?: boolean
  /** 내장 화면의 제목 줄에 있는 보기 전환이 고른 것 (`context.views`) */
  slotViews?: SlotViewsApi | null
  /** 칸 문서가 떠서 첫 화면을 그리기 전까지 칸 자리에 보일 것 (불러오는 중 표시). 없으면 빈 칸이 그대로 보인다 */
  cover?: React.ReactNode
}) {
  const ref = React.useRef<HTMLIFrameElement>(null)
  const { theme } = useTheme()
  const { data: settings } = useSettings()
  const t = useT()
  const [menu, setMenu] = React.useState<MenuAsk | null>(null)
  const [confirm, setConfirm] = React.useState<ConfirmAsk | null>(null)
  const [drag, setDrag] = React.useState<{ label: string; x: number; y: number } | null>(null)
  /** 칸이 자리를 알려 주는 끌기 (`drag_move`). 브라우저의 끌어 놓기를 쓰는 칸은 보내지 않는다 */
  const moving = React.useRef<PaneDrag | null>(null)
  React.useEffect(() => () => void (moving.current && remoteDrag.end(null)), [])
  const src = frameSrc(info, settings?.platform, liveBrowser)
  const ctxRef = React.useRef(context)
  ctxRef.current = context
  const activeRef = React.useRef(active)
  activeRef.current = active
  const slotRef = React.useRef(slotViews)
  slotRef.current = slotViews
  const ready = React.useRef(false)
  const [covered, setCovered] = React.useState(true)
  const lifting = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  React.useEffect(() => () => clearTimeout(lifting.current), [])
  const fileDrag = useFileDrag()
  const [fileOver, setFileOver] = React.useState(false)

  const handle = React.useRef<(m: Record<string, unknown>) => void>(() => {})
  const link = React.useMemo(() => new FrameLink(() => ref.current?.contentWindow, (m) => handle.current(m)), [])
  const post = React.useCallback((msg: Record<string, unknown>) => link.post(msg), [link])
  const init = React.useCallback(
    () =>
      post({
        kind: 'init',
        lang: info.lang,
        dir: info.dir,
        route,
        view: info.view ?? null,
        active: activeRef.current,
        theme,
        tokens_css: pluginTokensCss,
        locale_messages: info.locale_messages,
        context: ctxRef.current ?? null,
      }),
    [post, info, theme, route],
  )

  const hostCall = React.useCallback(
    (seq: unknown, method: string, args: unknown) =>
      call('plugins.host_call', { id: info.id, method, args }).then(
        (value) => post({ kind: 'result', seq, ok: true, value }),
        (e: unknown) => post({ kind: 'result', seq, ok: false, error: { code: errorCode(e), message: errorText(e) } }),
      ),
    [info.id, post],
  )

  /** 셸이 이 플러그인 대신 부르는 앱 RPC (되돌리기 · 칸 밖 놓기). 실패하면 토스트 */
  const hostCallOnce = React.useCallback(
    (method: string, args: unknown) =>
      call('plugins.host_call', { id: info.id, method, args }).catch((e: unknown) => {
        toast(t('common.error', { message: errorText(e) }), { level: 'error' })
        return undefined
      }),
    [info.id, t],
  )

  /** Finder 파일을 플러그인 데이터 폴더에 둔다. 서버가 filesystem 권한을 다시 본다 */
  const importFiles = React.useCallback(
    async (files: File[]): Promise<DroppedFile[]> => {
      if (!info.files) throw new Error(t('plugins.files.refused', { name: info.name }))
      const out: DroppedFile[] = []
      for (const f of files.slice(0, MAX_DROP_FILES)) out.push(await dropFile(info.id, f))
      return out
    },
    [info.files, info.id, info.name, t],
  )

  /** 플러그인이 데이터 폴더에 만든 파일을 다운로드 폴더에 둔다. 저장된 자리는 칸에 알리지 않는다 */
  const saveFile = React.useCallback(
    async (file: string) => {
      const { path, name } = await call('plugins.save_file', { id: info.id, file })
      const reveal = { label: t('settings.general.reveal'), onClick: () => void revealPath(path) }
      toast(t('common.saved'), { level: 'ok', description: name, action: inTauri ? reveal : undefined })
      return { name }
    },
    [info.id, t],
  )

  const onFileDrop = (e: React.DragEvent) => {
    e.preventDefault()
    setFileOver(false)
    if (!info.files) return
    const rect = ref.current?.getBoundingClientRect()
    const x = Math.round(e.clientX - (rect?.left ?? 0))
    const y = Math.round(e.clientY - (rect?.top ?? 0))
    void importFiles(Array.from(e.dataTransfer.files)).then(
      (items) => {
        if (items.length) post({ kind: 'files', items, x, y })
      },
      (err: unknown) => toast(t('common.error', { message: errorText(err) }), { level: 'error' }),
    )
  }

  React.useEffect(() => {
    const inShell = (m: Record<string, unknown>): DragPoint | null => {
      const r = ref.current?.getBoundingClientRect()
      return r && typeof m.x === 'number' && typeof m.y === 'number' ? { x: r.left + m.x, y: r.top + m.y } : null
    }
    handle.current = (m) => {
      if (!ref.current) return
      switch (m.kind) {
        case 'ready':
          ready.current = true
          init()
          clearTimeout(lifting.current)
          lifting.current = setTimeout(() => setCovered(false), COVER_LINGER_MS)
          if (targetRef.current) post({ kind: 'tour', target: targetRef.current })
          retryCommand()
          break
        case 'action':
          if (info.builtin && isShellAction(m.name)) shellAction(m.name)
          break
        case 'slot_view':
          if (info.builtin) slotRef.current?.pick(String(m.key))
          break
        case 'slot_choose':
          if (info.builtin) slotRef.current?.choose(String(m.view), String(m.use))
          break
        case 'call':
          // 플러그인이 다른 id 를 넣어도 자기 id 로만 보낸다.
          call('plugins.call', { id: info.id, method: String(m.method ?? ''), args: m.args ?? {} }).then(
            (value) => post({ kind: 'result', seq: m.seq, ok: true, value }),
            (e: unknown) => post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'error', message: pluginErrorText(e) } }),
          )
          break
        case 'host': {
          const method = String(m.method ?? '')
          // 내장 window 화면은 앱 화면이라 자기 확인 창을 쓴다. 외부 플러그인의 지우기만 셸이 묻는다
          const ask = info.builtin ? undefined : CONFIRM[method]
          const show = (body?: string) =>
            ask &&
            setConfirm({
              seq: m.seq,
              title: t(ask),
              body,
              confirm: t('common.delete'),
              danger: true,
              then: () => void hostCall(m.seq, method, m.args ?? {}),
            })
          const target = (m.args as { ref?: unknown } | undefined)?.ref
          if (ask && method === 'app.delete' && typeof target === 'string') void deletedWith(target).then((body) => show(body || undefined))
          else if (ask) show()
          else void hostCall(m.seq, method, m.args ?? {})
          break
        }
        case 'menu': {
          const rect = ref.current.getBoundingClientRect()
          setMenu({ seq: m.seq, x: rect.left + Number(m.x ?? 0), y: rect.top + Number(m.y ?? 0), items: menuItems(m.items) })
          break
        }
        case 'confirm':
          setConfirm({ seq: m.seq, title: clip(m.title), body: m.body ? clip(m.body, 600) : undefined, confirm: clip(m.confirm) || t('plugins.view.confirm'), danger: !!m.danger })
          break
        case 'open_task':
          if (typeof m.ref === 'string') go(taskRoute(m.ref))
          break
        case 'drag_start': {
          const label = clip(m.label)
          setDrag({ label, x: -1, y: -1 })
          const task = typeof m.ref === 'string' ? m.ref : null
          setPluginDrag({ plugin: info.id, label, ref: task })
          moving.current = { open: `${PLUGIN_TASK}${task ?? ''}`, title: label }
          break
        }
        case 'drag_move': {
          const point = inShell(m)
          if (moving.current && point) remoteDrag.move(moving.current, point)
          break
        }
        case 'drag_end':
          remoteDrag.end(moving.current ? inShell(m) : null)
          moving.current = null
          setDrag(null)
          setPluginDrag(null)
          break
        case 'undo':
          if (typeof m.ref === 'string') {
            const target = m.ref
            pushUndo(clip(m.label), () => hostCallOnce('app.undo', { ref: target }))
          }
          break
        case 'turn_closed':
          if (info.builtin && typeof m.key === 'string') closeTurn(m.key)
          break
        case 'error_help':
          if (info.builtin && typeof m.text === 'string') void openErrorHelp({ text: m.text, failures: failuresOf(m.text) })
          break
        case 'key':
          if (isShellKey(m))
            window.dispatchEvent(
              new KeyboardEvent('keydown', { key: String(m.key), code: String(m.code ?? ''), metaKey: !!m.metaKey, ctrlKey: !!m.ctrlKey, shiftKey: !!m.shiftKey, altKey: !!m.altKey }),
            )
          break
        case 'hold':
          holdFromFrame(m.on, m.key)
          break
        case 'import_files': {
          const list = Array.isArray(m.files) ? m.files.filter((f): f is File => f instanceof File) : []
          void importFiles(list).then(
            (items) => post({ kind: 'result', seq: m.seq, ok: true, value: { items } }),
            (e: unknown) => post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'forbidden', message: errorText(e) } }),
          )
          break
        }
        case 'save_file':
          void saveFile(String(m.file ?? '')).then(
            (value) => post({ kind: 'result', seq: m.seq, ok: true, value }),
            (e: unknown) => post({ kind: 'result', seq: m.seq, ok: false, error: { code: errorCode(e), message: errorText(e) } }),
          )
          break
        case 'tour_rect': {
          if (typeof m.target !== 'string' || !activeRef.current) break
          const r = m.rect as { x: number; y: number; width: number; height: number } | null
          const box = ref.current.getBoundingClientRect()
          setFrameTourRect(m.target, r ? new DOMRect(box.left + r.x, box.top + r.y, r.width, r.height) : null)
          break
        }
        case 'open':
          if (typeof m.url === 'string' && /^https?:\/\//i.test(m.url)) void openUrl(m.url)
          break
        case 'toast': {
          const level = LEVELS.includes(m.level as Level) ? (m.level as Level) : 'info'
          toast(String(m.text ?? '').slice(0, 300), { level })
          break
        }
        case 'go': {
          const to = fromTarget(m.route)
          if (to) go(to)
          break
        }
      }
    }
    const onMessage = (ev: MessageEvent) => link.fromWindow(ev)
    window.addEventListener('message', onMessage)
    return () => window.removeEventListener('message', onMessage)
  }, [link, info.id, info.builtin, init, post, hostCall, hostCallOnce, importFiles, saveFile, t])

  // 끌기가 칸 밖으로 나가면 셸이 미리보기를 그린다.
  React.useEffect(() => {
    if (!drag) return
    // 자리를 알려 주는 칸은 끝도 스스로 알린다
    const lost = () => (moving.current && remoteDrag.end(null), (moving.current = null), end())
    const move = (e: DragEvent) => setDrag((d) => (d ? { ...d, x: e.clientX, y: e.clientY } : d))
    const end = () => (setDrag(null), setPluginDrag(null))
    // 끄는 동안에는 pointermove 가 오지 않는다. 오면 칸이 끝을 알리지 못한 끌기다
    const ends = ['drop', 'dragend', 'pointermove'] as const
    window.addEventListener('dragover', move)
    for (const k of ends) window.addEventListener(k, lost)
    return () => {
      window.removeEventListener('dragover', move)
      for (const k of ends) window.removeEventListener(k, lost)
    }
  }, [drag])

  // 같은 칸에서 보기 · 언어만 바뀌면(목록 ↔ 보드) 문서를 다시 읽지 않고 init 을 새로 보낸다
  const view = info.view ?? null
  React.useEffect(() => {
    if (ready.current) init()
  }, [view, info.lang])

  React.useEffect(() => {
    if (ready.current) post({ kind: 'theme', theme, tokens_css: pluginTokensCss })
  }, [theme, post])

  React.useEffect(() => {
    if (context) post({ kind: 'context', context })
  }, [context, post])

  React.useEffect(() => {
    if (!ready.current) return
    post({ kind: 'active', active })
    if (active) post({ kind: 'tick' })
    if (active) retryCommand()
  }, [active, post])

  const commandView = info.builtin ? (info.view ?? '') : null
  React.useEffect(() => {
    if (commandView === null) return
    return onCommand((c) => {
      if (!ready.current || !activeRef.current || !COMMAND_VIEWS[c].includes(commandView)) return false
      post({ kind: 'command', name: c })
      return true
    })
  }, [commandView, post])

  const routeKey = JSON.stringify(route ?? null)
  React.useEffect(() => {
    if (ready.current) post({ kind: 'route', route })
  }, [routeKey])

  // 튜토리얼이 비출 대상이 칸 안에 있을 수 있어 보이는 칸에 알린다
  const step = useTourStep()
  const target = active ? tourTarget(step) : null
  const targetRef = React.useRef(target)
  targetRef.current = target
  React.useEffect(() => {
    if (ready.current) post({ kind: 'tour', target })
    return () => {
      if (target) setFrameTourRect(target, null)
    }
  }, [target, post])

  useServerEvent((e) => {
    const scope = eventScope(e.kind, (e.data as { scope?: string } | undefined)?.scope)
    if (scope && info.scopes?.includes(scope)) post({ kind: 'event', event: e })
  })

  // 고르기와 닫기가 한 번씩 불려도 답은 한 번만 보낸다.
  const answered = React.useRef<unknown>(null)
  const answerMenu = (id: string | null) => {
    if (menu && answered.current !== menu) {
      answered.current = menu
      post({ kind: 'menu_result', seq: menu.seq, id })
    }
    setMenu(null)
  }
  const answerConfirm = (ok: boolean) => {
    if (!confirm || answered.current === confirm) return
    answered.current = confirm
    if (confirm.then) {
      if (ok) confirm.then()
      else post({ kind: 'result', seq: confirm.seq, ok: false, error: { code: 'canceled', message: t('common.cancel') } })
    } else post({ kind: 'confirm_result', seq: confirm.seq, ok })
    setConfirm(null)
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <iframe
        ref={ref}
        title={label ?? info.name}
        src={src}
        data-plugin-frame={info.id}
        onLoad={() => link.loaded()}
        sandbox="allow-scripts allow-same-origin allow-forms"
        className={cn('h-full w-full flex-1 border-0 bg-bg', fileDrag && !ownDrops && 'pointer-events-none')}
        aria-label={label ?? t('plugins.frame_label', { name: info.name })}
      />
      {cover && covered ? (
        <div data-frame-cover className="pointer-events-none absolute inset-0 flex flex-col bg-bg">
          {cover}
        </div>
      ) : null}
      {fileDrag && !ownDrops ? (
        <div
          data-plugin-drop={info.id}
          className={cn(
            'absolute inset-2 flex items-center justify-center gap-2 rounded-lg border-2 border-dashed text-sub',
            !info.files ? 'border-transparent bg-bg/60 text-ink2' : fileOver ? 'border-ring bg-selected text-ink' : 'border-line bg-bg/70 text-ink2',
          )}
          onDragOver={(e) => {
            if (!info.files) return
            e.preventDefault()
            e.dataTransfer.dropEffect = 'copy'
            if (!fileOver) setFileOver(true)
          }}
          onDragLeave={() => setFileOver(false)}
          onDrop={onFileDrop}
        >
          <FileUp className="size-4" aria-hidden />
          {info.files ? t('plugins.files.drop_here', { name: info.name }) : t('plugins.files.refused', { name: info.name })}
        </div>
      ) : null}
      {menu ? (
        <Menu open onOpenChange={(o) => !o && answerMenu(null)}>
          <MenuTrigger asChild>
            <span aria-hidden className="pointer-events-none fixed size-0" ref={at(menu.x, menu.y)} />
          </MenuTrigger>
          <MenuContent align="start" sideOffset={0} data-plugin-menu={info.id}>
            {menu.items.map((it, i) =>
              'separator' in it ? (
                <MenuSeparator key={`s${i}`} />
              ) : (
                <MenuItem key={it.id} disabled={it.disabled} danger={it.danger} onSelect={() => answerMenu(it.id)}>
                  {it.label}
                </MenuItem>
              ),
            )}
          </MenuContent>
        </Menu>
      ) : null}
      {confirm ? (
        <AlertDialog
          open
          onOpenChange={(o) => !o && answerConfirm(false)}
          title={confirm.title}
          description={confirm.body}
          confirmLabel={confirm.confirm}
          cancelLabel={t('common.cancel')}
          danger={confirm.danger}
          onConfirm={() => answerConfirm(true)}
        />
      ) : null}
      {drag && drag.x >= 0 ? (
        <div
          aria-hidden
          data-plugin-drag
          className="pointer-events-none fixed z-50 rounded-md border border-line bg-panel px-2 py-1 text-sub text-ink shadow-md"
          ref={at(drag.x + DRAG_OFFSET, drag.y + DRAG_OFFSET)}
        >
          {drag.label}
        </div>
      ) : null}
    </div>
  )
}
