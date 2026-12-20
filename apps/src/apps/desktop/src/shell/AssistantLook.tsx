// AI 비서의 지금 캐릭터: 만든 것이 있으면 그 모습, 없으면 기본 캐릭터. 만든 캐릭터에 없는 모습은 「평소」를 쓴다.
import { cn } from '@tting-task-manager/ui'
import type { AssistantMoodId } from '../api-types'
import { AssistantFace } from './AssistantFace'
import { useMedia } from './assistant-media'
import { useLatest } from './data'

export function AssistantLook({ mood = 'idle', round, className }: { mood?: AssistantMoodId; round?: boolean; className?: string }) {
  const made = useLatest('assistant.get', {}, { scopes: ['assistant'] }).data?.character
  const shown = made ? (made.moods[mood] ? mood : made.moods.idle ? 'idle' : null) : null
  const media = useMedia(made && shown ? `${made.made_at}:${shown}` : null, { mood: shown ?? 'idle' })
  if (!shown) return <AssistantFace mood={mood} className={className} />
  // 받는 동안 기본 캐릭터가 잠깐 보이지 않게 자리만 둔다
  if (!media) return <span data-mood={mood} className={cn('block', className)} />
  const shape = cn(media.mime === 'image/svg+xml' ? 'object-contain' : 'object-cover', !round && media.mime !== 'image/svg+xml' && 'rounded-lg', round && 'rounded-full', className)
  if (media.mime.startsWith('video/')) return <video src={media.url} autoPlay loop muted playsInline data-mood={mood} data-made className={shape} />
  return <img src={media.url} alt="" data-mood={mood} data-made className={shape} />
}
