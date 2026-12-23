// 흘러나오는 답 글 (화면 없이 시험한다)

/**
 * 답이 끝나도 그 글이 든 기록을 다시 읽을 때까지 화면에 둔다.
 * 끝나자마자 지우면 기록이 올 때까지 답이 사라졌다 다시 나타나고, 그 높이만큼 대화가 튄다.
 */
export interface Flow {
  text: string
  /** 답이 끝났나 */
  over: boolean
  /** 답이 끝난 때 받아 둔 기록. 기록이 이것과 달라지면 끝난 글은 기록에 있다 */
  had: unknown
}

export const NO_FLOW: Flow = { text: '', over: false, had: undefined }

/** 글이 더 왔다. 끝난 글 뒤에 온 것이면 새 답이다 */
export const flowMore = (f: Flow, text: string): Flow => ({ text: f.over ? text : f.text + text, over: false, had: undefined })

/** 답이 끝났다. `records` 는 지금 받아 둔 기록 */
export const flowOver = (f: Flow, records: unknown): Flow => (f.text ? { text: f.text, over: true, had: records } : NO_FLOW)

/** 화면에 둘 글. 끝난 글은 기록을 다시 읽으면 내린다 */
export const flowShown = (f: Flow, records: unknown): string => (f.over && records !== f.had ? '' : f.text)
