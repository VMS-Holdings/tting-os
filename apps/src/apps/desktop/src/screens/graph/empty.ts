// 캔버스에 개념이 하나도 없을 때 무엇을 말할지
export interface GraphFilter {
  types?: string[]
  tier?: string
}

/** 거르기(종류 · 단계)를 건 결과가 없는 것(filtered)인지, 개념이 아직 하나도 쌓이지 않은 것(none)인지 */
export const emptyKind = (filter: GraphFilter): 'filtered' | 'none' => (filter.types?.length || filter.tier ? 'filtered' : 'none')
