// 보낼 때 함께 붙이는 그림: 그림 결과물은 표시(점 · 영역 · 글)를 그려 넣은 한 장, PDF 영역은 그 부분을 잘라 한 장씩
import { loadPdfjs } from '@tting-task-manager/ui'
import { call } from '../../api'
import type { Preview, PreviewComment } from '../../api-types'
import { type DraftFile, uploadFiles } from '../files'
import { bytesOf } from './outputs'

/** 보내는 그림의 긴 변 */
const MAX_SIDE = 1600

const token = (name: string, fallback: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim() || fallback

function toBlob(c: HTMLCanvasElement): Promise<Blob> {
  return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error('canvas is empty'))), 'image/png'))
}

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((ok, no) => {
    const img = new Image()
    img.onload = () => ok(img)
    img.onerror = () => no(new Error('image did not load'))
    img.src = url
  })
}

function tag(g: CanvasRenderingContext2D, x: number, y: number, label: string, bg: string, fg: string, scale: number) {
  g.font = `600 ${Math.round(12 * scale)}px ui-monospace, monospace`
  const w = g.measureText(label).width + 10 * scale
  const h = 18 * scale
  g.fillStyle = bg
  g.beginPath()
  g.roundRect(x, y, w, h, h / 2)
  g.fill()
  g.fillStyle = fg
  g.textBaseline = 'middle'
  g.fillText(label, x + 5 * scale, y + h / 2)
  return w
}

/** 그림 위에 코멘트 표시를 그린다 */
export async function annotate(url: string, comments: PreviewComment[]): Promise<Blob> {
  const img = await loadImage(url)
  const w0 = img.naturalWidth || 1200
  const h0 = img.naturalHeight || 800
  const k = Math.min(1, MAX_SIDE / Math.max(w0, h0))
  const c = document.createElement('canvas')
  c.width = Math.round(w0 * k)
  c.height = Math.round(h0 * k)
  const g = c.getContext('2d')!
  g.drawImage(img, 0, 0, c.width, c.height)
  const accent = token('--accent', 'orangered')
  const onAccent = token('--on-accent', 'white')
  const warn = token('--warn', 'goldenrod')
  const ink = token('--ink', 'black')
  const s = Math.max(1, c.width / 800)
  for (const m of comments) {
    if (!m.rect) continue
    const [x, y, w, h] = [m.rect[0] * c.width, m.rect[1] * c.height, m.rect[2] * c.width, m.rect[3] * c.height]
    const label = `c${m.n}`
    if (m.mark === 'text') {
      g.font = `500 ${Math.round(13 * s)}px -apple-system, sans-serif`
      const tw = g.measureText(m.body).width
      g.fillStyle = token('--warn-soft', 'lightyellow')
      g.strokeStyle = warn
      g.lineWidth = 1.5 * s
      g.beginPath()
      g.roundRect(x, y - 12 * s, tw + 44 * s, 24 * s, 6 * s)
      g.fill()
      g.stroke()
      tag(g, x + 3 * s, y - 9 * s, label, accent, onAccent, s)
      g.fillStyle = ink
      g.font = `500 ${Math.round(13 * s)}px -apple-system, sans-serif`
      g.fillText(m.body, x + 38 * s, y)
    } else if (m.mark === 'pin') {
      g.fillStyle = accent
      g.beginPath()
      g.arc(x, y, 5 * s, 0, Math.PI * 2)
      g.fill()
      tag(g, x + 6 * s, y - 24 * s, label, accent, onAccent, s)
    } else {
      g.strokeStyle = accent
      g.lineWidth = 2.5 * s
      g.setLineDash([6 * s, 4 * s])
      g.strokeRect(x, y, w, h)
      g.setLineDash([])
      tag(g, x - 8 * s, y - 10 * s, label, accent, onAccent, s)
    }
  }
  return toBlob(c)
}

/** PDF 한 쪽의 영역을 잘라 낸다 */
export async function cropPdf(data: Uint8Array, page: number, rect: [number, number, number, number]): Promise<Blob> {
  const m = await loadPdfjs()
  const task = m.getDocument({ data: data.slice() })
  try {
    const doc = await task.promise
    const p = await doc.getPage(page)
    const vp = p.getViewport({ scale: 2 })
    const full = document.createElement('canvas')
    full.width = Math.floor(vp.width)
    full.height = Math.floor(vp.height)
    await p.render({ canvas: full, viewport: vp }).promise
    const [x, y, w, h] = [rect[0] * full.width, rect[1] * full.height, Math.max(8, rect[2] * full.width), Math.max(8, rect[3] * full.height)]
    const c = document.createElement('canvas')
    c.width = Math.round(w)
    c.height = Math.round(h)
    c.getContext('2d')!.drawImage(full, x, y, w, h, 0, 0, c.width, c.height)
    return toBlob(c)
  } finally {
    void task.destroy()
  }
}

const draftOf = (blob: Blob, name: string): DraftFile => ({ key: crypto.randomUUID(), blob, name, mime: 'image/png', size: blob.size, thumb: null, pasted: false })

/** 보내는 코멘트 가운데 그림이 필요한 것에 붙일 파일을 올리고 `{ comment, file }` 을 돌려준다. 못 만든 것은 빼고 보낸다 */
export async function shotsFor(list: PreviewComment[], previews: Preview[]): Promise<{ comment: string; file: string }[]> {
  const made: { comment: string; draft: DraftFile }[] = []
  for (const p of previews) {
    const mine = list.filter((c) => c.preview_id === p.id && c.rect)
    if (!mine.length || (p.kind !== 'image' && p.kind !== 'pdf')) continue
    try {
      const { url } = await call('preview.file', { id: p.id })
      if (p.kind === 'image') made.push({ comment: mine[0]!.id, draft: draftOf(await annotate(url, mine), `${p.name}.comments.png`) })
      else {
        const bytes = await bytesOf(url)
        for (const c of mine) if (c.page) made.push({ comment: c.id, draft: draftOf(await cropPdf(bytes, c.page, c.rect!), `${p.name}.p${c.page}.c${c.n}.png`) })
      }
    } catch {
      continue
    }
  }
  if (!made.length) return []
  const ids = await uploadFiles(
    made.map((m) => m.draft),
    () => undefined,
  )
  return ids ? made.map((m, i) => ({ comment: m.comment, file: ids[i]! })) : []
}
