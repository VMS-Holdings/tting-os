// 자유 대화 시트 (Today 오른쪽): 모델 고르기 + 대화
import { ChatMessage, Composer, EmptyState, Markdown, ModelPicker, ScrollArea, Sheet, SheetContent } from '@tting-os/ui'
import { MessagesSquare } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { useLiveChat } from '../../parts/live-chat'
import { modelOptions, pickerLabels } from '../../parts/models'
import { act, useLatest } from '../../shell/data'

export function ChatSheet({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {}, { active: open })
  const [model, setModel] = React.useState<string>()
  const { session, lines, busy, send, stop } = useLiveChat(model)
  const [text, setText] = React.useState('')
  const end = React.useRef<HTMLDivElement>(null)

  React.useEffect(() => {
    if (!model && agents.data) setModel(agents.data.system_models.conversation || agents.data.chat_models[0])
  }, [agents.data, model])

  React.useEffect(() => end.current?.scrollIntoView({ block: 'end' }), [lines])

  const submit = () => {
    const q = text.trim()
    if (!q) return
    setText('')
    void send(q)
  }

  const changeModel = (m: string) => {
    setModel(m)
    if (session) void act('chat.set_model', { session: session.id, model: m })
  }

  const turns = session ? Math.max(session.turns, lines.filter((l) => l.role === 'user').length) : 0
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        title={t('today.chat_title')}
        description={t('today.chat_desc')}
        closeLabel={t('common.close')}
        actions={
          <ModelPicker
            value={model}
            onChange={changeModel}
            models={modelOptions(agents.data?.chat_models ?? [])}
            turns={turns}
            labels={pickerLabels(t('common.model'), t('chat.engine_locked'))}
            aria-label={t('common.model')}
          />
        }
        footer={
          <Composer
            value={text}
            onChange={setText}
            onSubmit={submit}
            onStop={stop}
            busy={busy}
            placeholder={t('today.chat_placeholder')}
            labels={{ send: t('chat.send'), stop: t('chat.stop') }}
          />
        }
      >
        <ScrollArea className="flex-1">
          <div className="flex flex-col gap-4 p-4">
            {lines.length === 0 ? (
              <EmptyState icon={<MessagesSquare />} title={t('today.chat_empty')} description={t('today.chat_empty_desc')} />
            ) : (
              lines.map((l, i) => (
                <ChatMessage key={i} role={l.role}>
                  {l.role === 'assistant' ? <Markdown compact>{l.text}</Markdown> : <span className="text-sub">{l.text}</span>}
                </ChatMessage>
              ))
            )}
            <div ref={end} />
          </div>
        </ScrollArea>
      </SheetContent>
    </Sheet>
  )
}
