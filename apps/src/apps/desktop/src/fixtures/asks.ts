// Run 의 질문 · 지난 결과 자리. 씨앗은 `?seed=asks` 에만 있다.
import type { Run } from '../api-types'
import { MESSAGES, push } from './chat-data'
import { ASKS, RUNS } from './data'

const tool = (session: string, id: string, name: string, summary: string, minAgo: number) =>
  push(session, 'tool', `${name}: ${summary}`, { tool: { id, name, input: {}, parent: null, isError: false, done: true } }, minAgo)

const QUESTIONS: Run['questions'] = [
  {
    question: 'Should the report list only the top 5 advertisers, or all of them?',
    why: 'With more than 40 advertisers the message can hit Slack\'s 4,000-character limit and get truncated.',
    assumed: 'Top 5 in the message, the rest in a thread reply',
  },
  {
    question: 'Which channel should the report go to?',
    why: 'Both #ads-report and #growth read these numbers, and posting to both makes two threads to follow.',
    assumed: '#ads-report only',
  },
  {
    question: 'Should weekends be reported too?',
    why: 'Nobody is on call on weekends, but the Monday numbers would then cover three days in one message.',
    assumed: 'Weekdays only',
  },
]

if (ASKS) {
  const patch = (id: string, p: Partial<Run>) => void Object.assign(RUNS.find((r) => r.id === id)!, p)
  patch('R4002', { questions: QUESTIONS })

  patch('R4003', { summary: null, preview: null, questions: QUESTIONS.slice(1), waiting_for: 'answer' })
  MESSAGES.S3103 = []
  push('S3103', 'user', 'Plan the daily report rollout.', {}, 120)
  tool('S3103', 'q1', 'Read', 'docs/report-rollout.md', 80)
  tool('S3103', 'q2', 'run_ask', 'Two things to decide before the rollout', 71)
  push('S3103', 'assistant', 'I need two decisions before I go on.', {}, 70)

  patch('R4001', { summary: 'Merged the daily billing query.' })
  MESSAGES.S3101 = []
  push('S3101', 'user', 'Write the daily ad billing aggregation query.', {}, 400)
  tool('S3101', 'l0', 'run_done', 'Merged the daily billing query', 399)
  push('S3101', 'user', 'Now backfill last quarter.', {}, 390)
  for (let i = 1; i <= 120; i++) {
    tool('S3101', `l${i}`, 'Bash', `backfill day ${i}`, 380 - i)
    push('S3101', 'assistant', `Backfilled day ${i}.`, {}, 380 - i)
  }
}
