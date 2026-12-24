// 그래프의 종류: 엔티티(이름 있는 대상)와 그 엔티티에 대한 지식
/** TBox 의 엔티티 종류. 필터에 보이는 차례 */
export const ENTITY_TYPES = ['system', 'feature', 'external_service', 'project', 'dataset', 'spec', 'guide', 'glossary', 'person', 'analysis'] as const
export const STATEMENT_TYPES = ['policy', 'rule', 'decision', 'fact', 'promise', 'preference', 'issue', 'proposal', 'goal', 'request'] as const

const ENTITY = new Set<string>(ENTITY_TYPES)

export const isEntityType = (type: string | null | undefined): boolean => !!type && ENTITY.has(type)

/** 엔티티 파일이 모이는 폴더의 군집 (`<vault>/knowledge/entities`) */
export const isEntityCluster = (id: string | null | undefined): boolean => !!id && /(^|\/)knowledge\/entities$/.test(id)
