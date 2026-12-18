// AI 비서의 캐릭터와 persona 에 넣은 파일을 화면에 그릴 주소. 서버에서 조각으로 받아 blob 주소로 만든다.
import * as React from 'react'
import { call } from '../api'
import type { AssistantMoodId } from '../api-types'

export interface Media {
  url: string
  mime: string
}
type Which = { mood: AssistantMoodId } | { source: string; poster?: boolean }

const cache = new Map<string, Promise<Media>>()

async function read(which: Which): Promise<Media> {
  const parts: BlobPart[] = []
  let got = 0
  for (;;) {
    const p = await call('assistant.media_read', { ...which, offset: got })
    const bytes = Uint8Array.from(atob(p.data), (c) => c.charCodeAt(0))
    parts.push(bytes)
    got += bytes.length
    if (got >= p.size || !bytes.length) return { url: URL.createObjectURL(new Blob(parts, { type: p.mime })), mime: p.mime }
  }
}

/** `key` 가 같으면 한 번만 받는다. 모습은 만든 시각을, 파일은 id 를 키에 넣는다. null 이면 받지 않는다 */
export function useMedia(key: string | null, which: Which): Media | null {
  const [got, setGot] = React.useState<{ key: string; media: Media } | null>(null)
  const want = React.useRef(which)
  want.current = which
  React.useEffect(() => {
    if (!key) return
    let live = true
    let p = cache.get(key)
    if (!p) {
      p = read(want.current)
      cache.set(key, p)
      p.catch(() => cache.delete(key))
    }
    p.then(
      (media) => live && setGot({ key, media }),
      (e: unknown) => console.debug('[assistant.media]', e),
    )
    return () => {
      live = false
    }
  }, [key])
  return got && got.key === key ? got.media : null
}
