// 떠 있는 입력. 셸이 화면 자리 위에 한 번만 그린다: 오늘 · 할 일 · 대화 · Explorer 에는 늘 떠 있고, 그 밖의 화면에서는 N · 「새 할 일」로 불러낸다.
// 새 할 일: 보내면 할 일이 생기고 적은 글이 그 할 일 대화의 첫 메시지로 고른 모델에게 간다. 방이 열려 있으면 그 방에, 그 안에서 Run 을 열어 두었으면 그 Run 에 보낸다.
import { Button, FloatComposer, FloatDock, FloatTarget, Kbd, Menu, MenuContent, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuTrigger, ModelPicker, type RichInputHandle, toast } from '@tting-os/ui'
import { ChevronDown, Plus } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { useDraft } from '../parts/draft'
import { useDuplicates } from '../parts/duplicate'
import { modelOptions, pickerLabels, withCurrent } from '../parts/models'
import { mentioned, usePeople, withoutMention } from '../parts/people'
import { addFiles, AttachButton, DraftFiles, takeFiles, uploadFiles, useDraftFiles } from '../parts/files'
import { AssigneeField, DueField, ProjectField } from '../parts/task-fields'
import { act, useLatest } from './data'
import { closeFloat, FLOAT_SCREENS, focusDone, type NewTask, startNewTask, useFloat } from './float'
import { go, peekRoute, type Route, taskRoute } from './nav'
import { bodyOf, modelReady, titleOf } from './new-task'
import { useWorkspace } from './workspace'

const NEW = 'new'
const DRAFT = 'new-task'

export function FloatInput({ route }: { route: Route }) {
  const t = useT()
  const f = useFloat()
  /** 할 일 대화에 보내려고 제쳐 둔 Run. 다른 Run 을 열거나 Run 을 닫으면 잊는다 (설정에 다녀오는 동안은 둘 다 없다) */
  const [aside, setAside] = React.useState<string | null>(null)
  React.useEffect(() => {
    if (f.run ? f.run.key !== aside : f.room) setAside(null)
  }, [f.run?.key, f.room?.key])
  const room = f.summoned ? null : f.run && f.run.key !== aside ? f.run : f.room
  const always = FLOAT_SCREENS.includes(route.screen)
  const shown = !!room || always || f.summoned
  const input = React.useRef<RichInputHandle>(null)
  const draftKey = room ? room.key : DRAFT
  const [text, setText] = useDraft(draftKey)
  const files = useDraftFiles(draftKey)
  const [busy, setBusy] = React.useState(false)
  /** 첨부를 올리는 동안 0–1 */
  const [sent, setSent] = React.useState<number | null>(null)
  const [picked, setModel] = React.useState<string | null>(null)
  const [assignee, setAssignee] = React.useState<string | null>(null)
  const [due, setDue] = React.useState<string | null>(null)
  const [project, setProject] = React.useState<string | null>(null)
  const place = room ? null : f.place
  React.useEffect(() => setProject(place?.project ?? null), [place?.project])
  // 불러낸 입력은 다른 화면 · 다른 대화로 가면 닫는다 (쓰던 글은 남는다)
  React.useEffect(() => closeFloat, [route.screen, route.screen === 'chats' ? route.session : null])

  const workspace = useWorkspace()
  const people = usePeople()
  const agents = useLatest('agents.overview', {}, { scopes: ['agents', 'settings'] })
  const standard = agents.data?.system_models.conversation ?? null
  const model = room ? (room.model ?? room.session?.model ?? standard) : (picked ?? standard)
  // 준비되지 않았으면 할 일만 만든다
  const ready = modelReady(agents.data?.providers, model)
  const title = room ? '' : titleOf(text)
  const dup = useDuplicates(title)
  const hint = room || assignee ? null : mentioned(title, people)

  React.useEffect(() => {
    if (f.focus !== NEW || room || !shown) return
    input.current?.focus()
    focusDone()
  })

  // 토스트가 입력을 가리지 않게 입력의 윗변 높이를 알린다 (@tting-os/ui Toaster)
  const dock = React.useRef<HTMLDivElement>(null)
  React.useEffect(() => {
    const el = dock.current
    const root = document.documentElement.style
    if (!el) {
      root.removeProperty('--float-top')
      return
    }
    const tell = () => root.setProperty('--float-top', `${Math.round(window.innerHeight - el.getBoundingClientRect().top)}px`)
    const ro = new ResizeObserver(tell)
    ro.observe(el)
    window.addEventListener('resize', tell)
    return () => {
      ro.disconnect()
      window.removeEventListener('resize', tell)
      root.removeProperty('--float-top')
    }
  }, [shown])

  /** 첨부의 사본을 만들고 id 를 받는다. 못 올리면 null */
  const upload = async () => {
    if (!files.length) return []
    setSent(0)
    const ids = await uploadFiles(files, setSent)
    setSent(null)
    return ids
  }

  const create = async (open: boolean) => {
    const body = text.trim()
    // 글 없이 파일만 보내면 파일 이름이 제목이다
    const name = title || files[0]?.name
    if (!name || busy) return
    setBusy(true)
    const ids = await upload()
    if (!ids) return setBusy(false)
    const extra = bodyOf(body)
    const draft: NewTask = { title: name, ...(extra ? { body: extra } : {}), ...(assignee ? { assignee } : {}), ...(due ? { due } : {}), ...(project ? { project } : {}) }
    const item = await (place ? place.create(draft) : act('app.capture', { kind: 'task', status: 'todo', ...draft }))
    if (!item) return setBusy(false)
    setText('')
    takeFiles(DRAFT).sent()
    setAssignee(null)
    setDue(null)
    setProject(place?.project ?? null)
    dup.reset()
    // 모델 목록이 아직 오지 않았으면 기다렸다가 정한다
    const known = agents.data ?? (await act('agents.overview', {}))
    const to = picked ?? known?.system_models.conversation ?? null
    const made = to && modelReady(known?.providers, to) ? await act('chat.create', { task: item.ref, model: to }) : undefined
    const said = made && (await act('chat.send', { session: made.id, text: body, ...(ids.length ? { files: ids } : {}) }))
    // 대화가 시작되지 않아도 첨부는 할 일에 남긴다
    if (!said && ids.length) await act('files.attach', { task: item.ref, files: ids })
    setBusy(false)
    closeFloat()
    // 대화 화면에서는 그 자리에서 방이 열린다
    if (open || peekRoute().screen === 'rooms') go(taskRoute(item.ref))
    else toast(t('tasks.created', { title: item.title ?? item.ref }), { level: 'ok', onClick: () => go(taskRoute(item.ref)) })
  }

  const send = async () => {
    const q = text.trim()
    if (!room || busy || (!q && !files.length)) return
    setBusy(!!files.length)
    const ids = await upload()
    setBusy(false)
    if (!ids) return
    setText('')
    const held = takeFiles(draftKey)
    if (await room.send(q, ids)) held.sent()
    else (setText(q), held.back())
  }

  if (!shown) return null
  const choices = f.rooms
  const current = room ? room.key : NEW
  const label = room ? room.label : t('shell.new_task')
  const aim = (v: string) => {
    if (v === NEW) return startNewTask()
    if (f.run && (v === f.run.key || v === f.room?.key)) return setAside(v === f.run.key ? null : f.run.key)
    closeFloat()
    go(choices.find((c) => c.key === v)?.route ?? peekRoute())
  }
  const target =
    room || choices.length ? (
      <Menu>
        <MenuTrigger asChild>
          <FloatTarget aria-label={t('shell.float_to', { name: label })} data-testid="float-target">
            {room ? null : <Plus />}
            <span className="truncate">{label}</span>
            <ChevronDown />
          </FloatTarget>
        </MenuTrigger>
        <MenuContent align="start" side="top" className="max-w-pane-lg" data-testid="float-targets" onCloseAutoFocus={(e) => (e.preventDefault(), input.current?.focus())}>
          <MenuRadioGroup value={current} onValueChange={aim}>
            <MenuRadioItem value={NEW}>{t('shell.new_task')}</MenuRadioItem>
            {room || choices.length ? <MenuSeparator /> : null}
            {f.run ? <MenuRadioItem value={f.run.key}>{f.run.label}</MenuRadioItem> : null}
            {f.room && !choices.some((c) => c.key === f.room?.key) ? <MenuRadioItem value={f.room.key}>{f.room.label}</MenuRadioItem> : null}
            {choices.map((c) => (
              <MenuRadioItem key={c.key} value={c.key}>
                <span className="truncate">{c.label}</span>
              </MenuRadioItem>
            ))}
          </MenuRadioGroup>
        </MenuContent>
      </Menu>
    ) : (
      <FloatTarget disabled data-testid="float-target">
        <Plus />
        <span className="truncate">{label}</span>
      </FloatTarget>
    )

  const picker = room ? (
    room.session && room.models ? (
      <ModelPicker
        className="w-auto min-w-0 shrink-0"
        value={room.session.model ?? undefined}
        models={modelOptions(withCurrent(room.models, room.session.model))}
        turns={room.session.turns}
        labels={pickerLabels(t('common.model'), t('chat.engine_locked'))}
        aria-label={t('common.model')}
        onChange={(m) => void act('chat.set_model', { session: room.session!.id, model: m }).then((r) => r && room.onModelChanged?.())}
      />
    ) : null
  ) : model ? (
    <ModelPicker
      className="w-auto min-w-0 shrink-0"
      value={model}
      models={modelOptions(withCurrent(agents.data?.chat_models ?? [], model))}
      labels={pickerLabels(t('common.model'))}
      aria-label={t('common.model')}
      onChange={setModel}
    />
  ) : null

  return (
    <FloatDock ref={dock} data-float={room ? 'room' : NEW}>
      <FloatComposer
        data-tour="float-composer"
        ref={input}
        value={text}
        onChange={setText}
        onSubmit={(mod) => void (room ? send() : create(mod))}
        onStop={room?.stop}
        onEscape={() => (input.current?.blur(), f.summoned ? (closeFloat(), true) : false)}
        busy={room?.busy}
        disabled={busy}
        placeholder={room ? room.placeholder : place?.label ? t('shell.float_placeholder_in', { name: place.label }) : t('shell.float_placeholder')}
        labels={{ send: t('chat.send'), stop: t('chat.stop'), drop: t('shell.float_drop') }}
        attach={<AttachButton disabled={busy} onPick={(list) => void addFiles(draftKey, { files: list, folders: [] }, 'pick').then(() => input.current?.focus())} />}
        files={files.length ? <DraftFiles draft={draftKey} files={files} disabled={busy} /> : undefined}
        filled={!!files.length}
        onFiles={(got, from) => void addFiles(draftKey, got, from).then(() => input.current?.focus())}
        target={target}
        top={
          dup.banner || (agents.data && !ready) ? (
            <>
              {agents.data && !ready ? (
                <div data-testid="float-no-model" className="flex min-h-7 items-center gap-2 px-1.5 text-meta text-ink2">
                  <span className="min-w-0 flex-1 truncate">{t(room ? 'shell.float_room_no_model' : 'shell.float_no_model')}</span>
                  <Button size="sm" variant="ghost" className="shrink-0" onClick={() => go({ screen: 'settings', tab: 'models' })}>
                    {t('shell.usage_models')}
                  </Button>
                </div>
              ) : null}
              {dup.banner}
            </>
          ) : undefined
        }
        hint={
          sent !== null ? (
            <span data-testid="float-progress">{t('shell.float_sending', { n: Math.round(sent * 100) })}</span>
          ) : // 대화 화면에서는 Enter 로도 그 방이 열린다
          room || route.screen === 'rooms' ? undefined : (
            <>
              <Kbd>⌘↵</Kbd>
              <span>{t('shell.float_open_hint')}</span>
            </>
          )
        }
        tools={
          <>
            {picker}
            {room ? null : (
              <span data-task-fields className="flex shrink-0 items-center">
                <AssigneeField value={assignee} onChange={setAssignee} />
                <DueField value={due} onChange={(d) => setDue(d || null)} />
                <ProjectField value={project} workspace={workspace} onChange={(p) => setProject(p || null)} />
              </span>
            )}
            {hint ? (
              <Button
                size="sm"
                variant="accent"
                className="shrink-0"
                data-testid="mention-suggest"
                onClick={() => {
                  setAssignee(hint.who.handle)
                  setText(withoutMention(text, hint.token))
                  input.current?.focus()
                }}
              >
                {t('tasks.mention_suggest', { name: hint.who.name })}
              </Button>
            ) : null}
          </>
        }
      />
    </FloatDock>
  )
}
