// 설정 → AI 비서: persona(이름 · 성격과 말투 · 생김새 · 직접 가진 이미지와 동영상)를 정하고 그걸로 캐릭터를 만든다. 캐릭터 묶음은 만든 결과만 보인다.
import { Button, cn, ErrorLine, FileChip, Input, Select, Switch, Textarea } from '@tting-os/ui'
import { Upload } from 'lucide-react'
import * as React from 'react'
import type { AssistantLibrary, AssistantMoodId, AssistantSource } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { fileKind, fileSize } from '../../parts/files'
import { useMedia } from '../../shell/assistant-media'
import { summon } from '../../shell/assistant-state'
import { AssistantLook } from '../../shell/AssistantLook'
import { act, useLatest } from '../../shell/data'
import { isDownloadError, onVoice, percentOf, voiceDownload, voiceError, voiceStatus, type VoiceStatus } from '../../shell/voice'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const SECONDS = [1, 2, 3, 4, 5]
const MOODS: { id: AssistantMoodId; label: MsgKey }[] = [
  { id: 'idle', label: 'assistant.mood_idle' },
  { id: 'called', label: 'assistant.mood_called' },
  { id: 'listen', label: 'assistant.mood_listen' },
  { id: 'think', label: 'assistant.mood_think' },
  { id: 'speak', label: 'assistant.mood_speak' },
]
/** 한 번에 보내는 조각 */
const PART = 3 * 1024 * 1024
/** 모델에게 보여 줄 동영상 한 장면의 긴 변 */
const STILL_SIDE = 1024

export function AssistantPage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  const lib = useLatest('assistant.get', {}, { scopes: ['assistant'] }).data
  if (!data) return null
  const a = data.assistant
  const key = data.platform.startsWith('macos') ? '⌘' : 'Ctrl'
  return (
    <SettingsPage title={t('settings.menu.assistant')} description={t('assistant.page_description', { key })}>
      <SettingsSection title={t('assistant.persona')}>
        <SettingsRow htmlFor="assistant-name" label={t('assistant.name')} hint={t('assistant.name_hint')}>
          <Saved value={a.name ?? ''} onSave={(v) => set('assistant.name', v)}>
            {(p) => <Input id="assistant-name" className="w-48" maxLength={40} placeholder={t('assistant.default_name')} disabled={busy} {...p} />}
          </Saved>
        </SettingsRow>
        <SettingsRow
          htmlFor="assistant-tone"
          label={t('assistant.tone')}
          hint={t('assistant.tone_hint')}
          below={
            <Saved value={a.persona ?? ''} onSave={(v) => set('assistant.persona', v)}>
              {(p) => <Textarea id="assistant-tone" rows={3} placeholder={t('assistant.tone_placeholder')} disabled={busy} {...p} />}
            </Saved>
          }
        />
        <SettingsRow
          htmlFor="assistant-look"
          label={t('assistant.look')}
          hint={t('assistant.look_hint')}
          below={
            <Saved value={a.look ?? ''} onSave={(v) => set('assistant.look', v)}>
              {(p) => <Textarea id="assistant-look" rows={2} placeholder={t('assistant.look_placeholder')} disabled={busy} {...p} />}
            </Saved>
          }
        />
        <SettingsRow label={t('assistant.files')} hint={t('assistant.files_hint')} below={<Sources sources={lib?.sources ?? []} />} />
        <SettingsRow
          label={t('assistant.make')}
          hint={t('assistant.make_hint')}
          below={lib?.error && !lib.making ? <ErrorLine>{t('assistant.make_failed', { message: lib.error })}</ErrorLine> : undefined}
        >
          <Button size="sm" variant="primary" data-testid="assistant-make" disabled={!lib || lib.making} onClick={() => void act('assistant.make_character', {})}>
            {lib?.making ? t('assistant.making') : lib?.character ? t('assistant.remake') : t('assistant.make')}
          </Button>
        </SettingsRow>
      </SettingsSection>
      <SettingsSection title={t('assistant.character')} description={t('assistant.character_hint')}>
        <SettingsBlock>
          <Character lib={lib} />
        </SettingsBlock>
      </SettingsSection>
      <SettingsSection title={t('assistant.calling')}>
        <SettingsRow htmlFor="assistant-desktop" label={t('assistant.desktop')} hint={t('assistant.desktop_hint', { key })}>
          <Switch id="assistant-desktop" checked={a.desktop.enabled} disabled={busy} onCheckedChange={(v) => void set('assistant.desktop.enabled', v)} />
        </SettingsRow>
        <SettingsRow label={t('assistant.show_after')} hint={t('assistant.show_after_hint', { key })}>
          <Select
            className="w-24"
            aria-label={t('assistant.show_after')}
            value={String(a.hold.show_ms)}
            onValueChange={(v) => void set('assistant.hold.show_ms', Number(v))}
            options={SECONDS.map((n) => ({ value: String(n * 1000), label: t('assistant.seconds', { n }) }))}
          />
        </SettingsRow>
        <SettingsRow htmlFor="assistant-voice" label={t('assistant.voice')} hint={t('assistant.voice_enabled_hint', { key })}>
          <Switch id="assistant-voice" checked={a.voice.enabled} disabled={busy} onCheckedChange={(v) => void set('assistant.voice.enabled', v)} />
        </SettingsRow>
        {a.voice.enabled ? (
          <>
            <SettingsRow label={t('assistant.voice_after')} hint={t('assistant.voice_after_hint', { key })}>
              <Select
                className="w-24"
                aria-label={t('assistant.voice_after')}
                value={String(a.hold.voice_ms)}
                onValueChange={(v) => void set('assistant.hold.voice_ms', Number(v))}
                options={SECONDS.map((n) => ({ value: String(n * 1000), label: t('assistant.seconds', { n }) }))}
              />
            </SettingsRow>
            <VoiceModel />
          </>
        ) : null}
        <SettingsRow label={t('assistant.try')} hint={t('assistant.try_hint')}>
          <Button size="sm" variant="secondary" data-testid="assistant-try" onClick={summon}>
            {t('assistant.try_button')}
          </Button>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}

/** 보이스 모드가 쓰는 음성 인식 모델: 받았는지 보여 주고, 없으면 여기서 받는다 */
function VoiceModel() {
  const t = useT()
  const [model, setModel] = React.useState<VoiceStatus['model'] | null>(null)
  const [error, setError] = React.useState<MsgKey | null>(null)
  React.useEffect(() => {
    let live = true
    const load = () => void voiceStatus().then((s) => live && setModel(s.model))
    load()
    const off = onVoice((e) => {
      if (e.kind === 'model') {
        if (e.done < e.total) setModel((m) => m && { ...m, downloading: { done: e.done, total: e.total } })
        else load()
      } else if (e.kind === 'error' && isDownloadError(voiceError(e.key))) (setError(voiceError(e.key)), load())
    })
    return () => {
      live = false
      off()
    }
  }, [])
  if (!model) return null
  const download = () => {
    setError(null)
    setModel({ ...model, downloading: { done: 0, total: model.bytes } })
    void voiceDownload()
  }
  return (
    <SettingsRow
      label={t('assistant.voice_model')}
      hint={model.present ? t('assistant.voice_model_hint') : t('assistant.voice_model_needed', { size: fileSize(model.bytes) })}
      below={error ? <ErrorLine>{t(error)}</ErrorLine> : undefined}
    >
      {model.present ? (
        <span data-testid="assistant-model" className="text-sub text-ink2">
          {t('assistant.voice_model_ready')}
        </span>
      ) : model.downloading ? (
        <span role="status" data-testid="assistant-model" className="text-sub text-ink2">
          {t('assistant.voice_model_downloading', { percent: percentOf(model.downloading) })}
        </span>
      ) : (
        <Button size="sm" variant="secondary" data-testid="assistant-model-download" onClick={download}>
          {t('voice.model_download')}
        </Button>
      )}
    </SettingsRow>
  )
}

/** 글 칸 하나: 쓰는 동안은 화면에만 두고, 칸을 떠날 때 바뀌었으면 저장한다 */
function Saved({ value, onSave, children }: { value: string; onSave: (v: string) => Promise<unknown>; children: (p: { value: string; onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => void; onBlur: () => void }) => React.ReactNode }) {
  const [text, setText] = React.useState(value)
  React.useEffect(() => setText(value), [value])
  return children({
    value: text,
    onChange: (e) => setText(e.target.value),
    onBlur: () => {
      if (text.trim() !== value) void onSave(text)
    },
  })
}

async function base64(part: Blob): Promise<string> {
  const bytes = new Uint8Array(await part.arrayBuffer())
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(s)
}

/** 조각으로 나눠 보낸다. 실패하면 act 가 알리고 undefined */
async function send(blob: Blob, first: { name: string; mime: string } | null, id?: string): Promise<string | undefined> {
  let at = 0
  do {
    const r = await act('assistant.source_put', { id, ...(id ? {} : first), offset: at, data: await base64(blob.slice(at, at + PART)), poster: !first })
    if (!r) return undefined
    id = r.id
    at += PART
  } while (at < blob.size)
  return id
}

/** 동영상의 한 장면. 모델은 동영상을 보지 못해 이것을 본다. 읽을 수 없는 동영상이면 null */
function stillOf(file: File): Promise<Blob | null> {
  return new Promise((done) => {
    const v = document.createElement('video')
    const url = URL.createObjectURL(file)
    const end = (b: Blob | null) => (URL.revokeObjectURL(url), done(b))
    v.muted = true
    v.playsInline = true
    v.preload = 'auto'
    v.onloadeddata = () => (v.currentTime = Math.min(0.5, (v.duration || 1) / 2))
    v.onseeked = () => {
      const scale = Math.min(1, STILL_SIDE / Math.max(v.videoWidth, v.videoHeight, 1))
      const c = document.createElement('canvas')
      c.width = Math.round(v.videoWidth * scale)
      c.height = Math.round(v.videoHeight * scale)
      c.getContext('2d')?.drawImage(v, 0, 0, c.width, c.height)
      c.toBlob(end, 'image/png')
    }
    v.onerror = () => end(null)
    v.src = url
  })
}

async function addSource(file: File): Promise<void> {
  const mime = file.type || 'application/octet-stream'
  const id = await send(file, { name: file.name, mime })
  if (!id || !mime.startsWith('video/')) return
  const still = await stillOf(file)
  if (still) await send(still, null, id)
}

const media = (f: File) => f.type.startsWith('image/') || f.type.startsWith('video/')

function Sources({ sources }: { sources: AssistantSource[] }) {
  const t = useT()
  const [over, setOver] = React.useState(false)
  const [sending, setSending] = React.useState(0)
  const add = async (files: File[]) => {
    const list = files.filter(media)
    setSending((n) => n + list.length)
    for (const f of list) {
      await addSource(f)
      setSending((n) => n - 1)
    }
  }
  return (
    <div className="flex flex-col gap-2">
      <label
        data-testid="assistant-drop"
        className={cn('flex cursor-default items-center gap-2 rounded-md border border-dashed border-input px-3 py-2.5 text-sub text-ink2 hover:bg-hover', over && 'border-accent bg-accent-soft text-ink')}
        onDragOver={(e) => (e.preventDefault(), setOver(true))}
        onDragLeave={() => setOver(false)}
        onDrop={(e) => {
          e.preventDefault()
          setOver(false)
          void add([...e.dataTransfer.files])
        }}
      >
        <Upload className="size-4 shrink-0" aria-hidden />
        <span className="min-w-0 flex-1">{sending ? t('assistant.sending', { n: sending }) : t('assistant.drop')}</span>
        <input
          type="file"
          multiple
          accept="image/*,video/*"
          className="sr-only"
          aria-label={t('assistant.files')}
          onChange={(e) => {
            void add([...(e.target.files ?? [])])
            e.target.value = ''
          }}
        />
      </label>
      {sources.length ? (
        <ul className="flex flex-wrap gap-2">
          {sources.map((s) => (
            <li key={s.id} data-testid="assistant-source">
              <SourceChip source={s} />
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}

function SourceChip({ source: s }: { source: AssistantSource }) {
  const t = useT()
  const image = s.mime.startsWith('image/')
  const thumb = useMedia(image ? `source:${s.id}` : s.poster ? `poster:${s.id}` : null, { source: s.id, poster: !image })
  return (
    <FileChip
      name={s.name}
      detail={fileSize(s.size)}
      kind={fileKind(s.name, s.mime)}
      thumb={thumb?.url ?? null}
      onRemove={() => void act('assistant.source_delete', { id: s.id })}
      labels={{ remove: t('assistant.remove_file', { name: s.name }) }}
    />
  )
}

/** 만든 결과: 고른 모습을 크게, 다섯 모습을 나란히 */
function Character({ lib }: { lib: AssistantLibrary | undefined }) {
  const t = useT()
  const [view, setView] = React.useState<AssistantMoodId>('idle')
  const made = lib?.character
  const shown = MOODS.find((m) => m.id === view) ?? MOODS[0]!
  return (
    <div className={cn('flex items-start gap-4', lib?.making && 'opacity-50')}>
      <div className="flex w-28 shrink-0 flex-col items-center gap-1.5 text-meta text-ink2">
        <div className="flex size-28 items-center justify-center rounded-lg bg-tertiary">
          <AssistantLook mood={view} className="size-24" />
        </div>
        {t(shown.label)}
      </div>
      <div role="group" aria-label={t('assistant.character')} className="grid min-w-0 flex-1 grid-cols-5 gap-2">
        {MOODS.map((m) => (
          <button
            key={m.id}
            type="button"
            data-mood-tile={m.id}
            aria-pressed={view === m.id}
            onClick={() => setView(m.id)}
            className={cn('flex min-w-0 cursor-default flex-col items-center gap-1 rounded-md border border-line p-1.5 text-meta text-ink hover:bg-hover', view === m.id && 'border-ring bg-hover')}
          >
            <span className="flex aspect-square w-full items-center justify-center rounded-sm bg-tertiary">
              <AssistantLook mood={m.id} className="size-3/4" />
            </span>
            <span className="max-w-full truncate">{t(m.label)}</span>
            <span className="max-w-full truncate text-min text-ink2">{!made ? t('assistant.mood_default') : made.moods[m.id] ? t('assistant.made') : t('assistant.made_same')}</span>
          </button>
        ))}
      </div>
    </div>
  )
}
