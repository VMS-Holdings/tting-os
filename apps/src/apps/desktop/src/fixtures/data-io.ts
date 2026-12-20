// 고정 자료: 가져오기 · 내보내기. 경로에 `bad` 가 들면 문제와 경고가 있는 결과, `missing` 이면 폴더가 없다는 오류를 낸다.
import type { DataCounts, DataExport, DataTally } from '../api-types'
import { FixtureError, type Handlers } from './types'

const HOME = '/Users/alex'
const counts = (created: number, updated = 0, unchanged = 0, conflicts = 0, failed = 0): DataCounts => ({ created, updated, unchanged, conflicts, failed })

function tally(path: string, dryRun: boolean): DataTally {
  if (path.includes('missing')) throw new FixtureError('invalid', `${path}: No such file or directory`)
  if (path.includes('bad')) {
    return {
      counts: { task: counts(2, 0, 0, 0, 1), chat: counts(1) },
      invalid: 1,
      problems: [
        { record: 'task', id: 'tracker:9', reason: 'task tracker:404 is not here' },
        { record: 'unknown', id: 'records/2026-12-10/task.jsonl:4', reason: 'not JSON: expected value at line 1 column 1' },
      ],
      warned: 1,
      warnings: [{ record: 'task', id: 'records/2026-12-10/task.jsonl:2', reason: 'made on 2026-12-11 but it is in records/2026-12-10/; put it in records/2026-12-11/' }],
      dry_run: dryRun,
    }
  }
  return { counts: { task: counts(12, 2, 30), chat: counts(3), memory_activity: counts(40) }, invalid: 0, problems: [], warned: 0, warnings: [], dry_run: dryRun }
}

export default {
  'data.info': () => ({ default_dir: `${HOME}/Downloads`, sections: ['tasks', 'chats', 'runs', 'files', 'memory', 'knowledge', 'graph', 'vault', 'notes'], modes: ['merge', 'add_only', 'overwrite'] }),
  'data.export': ({ dir, from, until }): DataExport => ({
    path: `${dir ?? `${HOME}/.tting/data/exports`}/tting-task-manager-20261218-091500`,
    exported_at: '2026-12-18T00:15:00Z',
    records: from || until ? 18 : 1284,
    days: from || until ? 3 : 47,
    counts: { task: 120, chat: 64, memory_activity: 1100 },
    missing_files: [],
  }),
  'data.import': ({ path, dry_run }) => tally(path, !!dry_run),
  'data.prepare': ({ dir }) => {
    if (!dir.startsWith('/')) throw new FixtureError('invalid', '`dir` must be an absolute path')
    return { path: dir, files: ['README.md', 'schema.json', 'manifest.json', 'records/'] }
  },
} satisfies Handlers
