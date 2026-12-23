// 흘러나오는 답 글 (화면 없이 시험한다)

/**
 * 답이 끝나도 그 글이 든 기록을 다시 읽을 때까지 화면에 둔다.
 * 끝나자마자 지우면 기록이 올 때까지 답이 사라졌다 다시 나타나고, 그 높이만큼 대화가 튄다.
 *
 * 답 도중에 끝난 문단은 서버가 바로 기록에 남긴다(도구를 쓰기 전의 글). 그 기록을 읽은 뒤에는 흘러나온 글에서 뺀다:
 * 빼지 않으면 같은 문단이 기록과 흘러나온 글 양쪽에 보인다.
 */
export interface Flow {
  /** 도구를 쓰기 전에 끝난 글. 기록에 보이면 화면에서 뺀다 */
  parts: string[]
  /** 쓰고 있는 글 */
  text: string
  /** 답이 끝났나 */
  over: boolean
  /** 답이 끝난 때 받아 둔 기록. 기록이 이것과 달라지면 끝난 글은 기록에 있다 */
  had: unknown
  /** 이 글이 오기 시작한 때 받아 둔 기록의 마지막 줄. 그 뒤의 기록만 이 답의 것이다 */
  from: number
}

export const NO_FLOW: Flow = { parts: [], text: '', over: false, had: undefined, from: -1 }

/** 글이 더 왔다. 끝난 글 뒤에 온 것이면 새 답이다. `lastSeq` 는 지금 받아 둔 기록의 마지막 줄 */
export function flowMore(f: Flow, text: string, lastSeq: number): Flow {
  if (f.over || (!f.parts.length && !f.text)) return { ...NO_FLOW, text, from: lastSeq }
  return { ...f, text: f.text + text }
}

/** 도구를 쓰기 시작했다: 여기까지 온 글은 끝난 문단이다 */
export const flowCut = (f: Flow): Flow => (f.over || !f.text.trim() ? f : { ...f, parts: [...f.parts, f.text], text: '' })

/** 답이 끝났다. `records` 는 지금 받아 둔 기록 */
export const flowOver = (f: Flow, records: unknown): Flow => (f.parts.length || f.text ? { ...f, over: true, had: records } : NO_FLOW)

/**
 * 화면에 둘 글. `written` 은 이 답이 시작된 뒤 기록에 남은 답 글이다(`flowWritten`).
 * 끝난 답은 기록을 다시 읽으면 모두 내리고, 그 전에는 기록에 이미 있는 문단만 뺀다.
 */
export function flowShown(f: Flow, records: unknown, written: readonly string[]): string {
  if (f.over && records !== f.had) return ''
  const left = written.map((w) => w.trim()).filter(Boolean)
  const take = (fits: (w: string) => boolean): string | null => {
    const i = left.findIndex(fits)
    return i < 0 ? null : left.splice(i, 1)[0]!
  }
  // 도중에 열어 뒷부분만 받은 문단은 기록의 끝과 같다
  const parts = f.parts.filter((p) => take((w) => w.endsWith(p.trim())) === null)
  // 도구 없이 이어 쓴 문단
  let text = f.text
  for (;;) {
    const rest = text.trimStart()
    const w = take((x) => rest.startsWith(x))
    if (w === null) break
    text = rest.slice(w.length).trimStart()
  }
  return parts.join('') + text
}

/** 이 답이 시작된 뒤 기록에 남은 답 글 */
export const flowWritten = (f: Flow, messages: readonly { role: string; seq: number; text: string | null }[]): string[] =>
  f.parts.length || f.text ? messages.filter((m) => m.role === 'assistant' && m.seq > f.from && m.text).map((m) => m.text!) : []
