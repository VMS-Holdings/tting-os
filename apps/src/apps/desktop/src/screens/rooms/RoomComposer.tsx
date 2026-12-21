// 대화 탭 작업대의 칸 아래 입력: 할 일 대화와 Run 이 저마다 하나씩 갖는다. 떠 있는 입력과 같은 부품으로 파일 고르기 · 끌어 놓기 · 그림 붙여넣기 · 모델 고르기를 한다.
import { Button, cn, FloatComposer, type RichInputHandle } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Effort, WorkArea } from '../../api-types'
import { useT } from '../../i18n'
import { useDraft } from '../../parts/draft'
import { addFiles, AttachButton, DraftFiles, takeFiles, uploadFiles, useDraftFiles } from '../../parts/files'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { joinModel, splitModel } from '../../parts/models'
import { CommentChip, useCommentChip } from '../../parts/preview/cards'
import { useCliReady } from '../../shell/CliReady'
import { modelReady } from '../../shell/clis'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import type { SessionView } from './useSession'

export interface ComposerModel {
  value: string | null
  area: WorkArea
  /** 영역보다 앞서는 기본 노력 (Run 의 역할) */
  effort?: Effort
  /** 시작한 대화는 같은 엔진의 모델로만 바꾼다. Run 은 지난 대화를 넘기므로 0 */
  turns?: number
  onChange: (model: string) => void
}

export function RoomComposer({
  draft,
  view,
  placeholder,
  model,
  send,
  stop,
  active,
  comments,
  focus,
  className,
  'data-testid': testid,
}: {
  /** 보내지 않은 글 · 첨부를 남겨 둘 자리 */
  draft: string
  view: SessionView
  placeholder: string
  model: ComposerModel
  /** 보내지 못했으면 undefined */
  send: (text: string, files: string[]) => Promise<unknown>
  stop?: () => void
  active: boolean
  /** 이 할 일의 보내기 전 결과물 코멘트를 칩으로 붙여 이곳에 보낸다 */
  comments?: { task: string; to: 'chat' | `run:${string}` }
  focus?: boolean
  className?: string
  'data-testid'?: string
}) {
  const t = useT()
  const input = React.useRef<RichInputHandle>(null)
  const [text, setText] = useDraft(draft)
  const files = useDraftFiles(draft)
  /** 첨부를 올리는 동안 0–1 */
  const [sent, setSent] = React.useState<number | null>(null)
  const agents = useLatest('agents.overview', {}, { active, scopes: ['agents', 'settings'] })
  const area = agents.data?.areas[model.area]
  const value = model.value ?? area?.model ?? null
  const { clis, none, openSetup } = useCliReady()
  const ready = modelReady(clis, value)
  const chip = useCommentChip(comments?.task, active)
  React.useEffect(() => {
    if (focus) input.current?.focus()
  }, [focus])

  const submit = async () => {
    const q = text.trim()
    const picked = chip.picked
    if (sent !== null || (!q && !files.length && !picked.length)) return
    let ids: string[] = []
    if (files.length) {
      setSent(0)
      const got = await uploadFiles(files, setSent)
      setSent(null)
      if (!got) return
      ids = got
    }
    setText('')
    const held = takeFiles(draft)
    view.setBusy(true)
    const r =
      picked.length && comments
        ? await act('preview.send', { task: comments.task, to: comments.to, ids: picked.map((c) => c.id), text: q, ...(ids.length ? { files: ids } : {}) })
        : await send(q, ids)
    if (r === undefined) (view.setBusy(false), setText(q), held.back())
    else {
      held.sent()
      if (picked.length) chip.clear()
    }
    view.reload()
  }

  const pick = (list: File[]) => void addFiles(draft, { files: list, folders: [] }, 'pick').then(() => input.current?.focus())
  return (
    <div className={cn('shrink-0 px-3 pt-1 pb-3', className)}>
      <FloatComposer
        inline
        data-testid={testid}
        ref={input}
        value={text}
        onChange={setText}
        onSubmit={() => void submit()}
        onStop={stop}
        busy={view.busy}
        disabled={sent !== null}
        placeholder={placeholder}
        labels={{ send: t('chat.send'), stop: t('chat.stop'), drop: t('shell.float_drop') }}
        attach={<AttachButton disabled={sent !== null} onPick={pick} />}
        files={files.length ? <DraftFiles draft={draft} files={files} disabled={sent !== null} /> : undefined}
        filled={!!files.length || !!chip.picked.length}
        onFiles={(got, from) => void addFiles(draft, got, from).then(() => input.current?.focus())}
        top={
          chip.unsent.length && comments ? (
            <CommentChip chip={chip} />
          ) : clis && agents.data && !ready ? (
            <div data-testid="room-no-model" className="flex min-h-7 items-center gap-2 px-1.5 text-meta text-ink2">
              <span className="min-w-0 flex-1 truncate">{t('shell.float_room_no_model')}</span>
              <Button size="sm" variant="ghost" className="shrink-0" onClick={none ? openSetup : () => go({ screen: 'settings', tab: 'models' })}>
                {t(none ? 'shell.cli_prepare_long' : 'shell.usage_models')}
              </Button>
            </div>
          ) : undefined
        }
        hint={sent !== null ? <span data-testid="room-progress">{t('shell.float_sending', { n: Math.round(sent * 100) })}</span> : undefined}
        tools={
          value ? (
            <ModelEffortPicker value={splitModel(value)} onChange={(v) => model.onChange(joinModel(v))} catalog={agents.data} standing={model.effort || area?.effort} turns={model.turns} />
          ) : null
        }
      />
    </div>
  )
}
