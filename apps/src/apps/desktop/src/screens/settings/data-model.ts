// 가져오기 · 내보내기 화면이 쓰는 순서와 합계.
import type { DataKind, DataSection, DataTally } from '../../api-types'

export const DATA_SECTIONS: readonly DataSection[] = ['tasks', 'chats', 'runs', 'files', 'memory', 'knowledge', 'graph', 'vault', 'notes']

/** 가져오는 순서와 같다 */
export const DATA_KINDS: readonly DataKind[] = ['task', 'folder', 'chat', 'run', 'preview_comment', 'file', 'memory', 'memory_link', 'memory_activity', 'vault_doc', 'graph_node', 'graph_edge', 'knowledge', 'knowledge_judgment', 'knowledge_conflict', 'note']

export function totals(t: DataTally): { created: number; updated: number; unchanged: number; conflicts: number; failed: number } {
  const sum = { created: 0, updated: 0, unchanged: 0, conflicts: 0, failed: t.invalid }
  for (const c of Object.values(t.counts)) {
    sum.created += c.created
    sum.updated += c.updated
    sum.unchanged += c.unchanged
    sum.conflicts += c.conflicts
    sum.failed += c.failed
  }
  return sum
}

/** 더하거나 고칠 것이 하나도 없다 */
export const nothingToDo = (t: DataTally): boolean => {
  const s = totals(t)
  return s.created + s.updated === 0
}
