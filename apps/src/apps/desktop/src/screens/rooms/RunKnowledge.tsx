// 끝난 Run 이 만들거나 고치는 지식. 받아들이기 전에는 무엇이 저장될지 보이고, 저장된 뒤에는 그 지식으로 가는 줄이 된다
import { TaggedListCard } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'

export function RunKnowledge({ run, active }: { run: string; active: boolean }) {
  const t = useT()
  const q = useLatest('knowledge.of_run', { run }, { active, scopes: ['knowledge', 'runs'] })
  const d = q.data
  if (!d?.items.length) return null
  return (
    <TaggedListCard
      data-testid="run-knowledge"
      title={t('chat.run_knowledge')}
      hint={d.held ? t('chat.run_knowledge_held') : undefined}
      items={d.items.map((k) => ({
        key: k.id,
        tag: k.change === 'new' ? t('chat.knowledge_new') : t('chat.knowledge_update'),
        strong: k.change === 'new',
        title: k.title,
        text: k.change === 'new' ? k.text : t('chat.knowledge_adds', { text: k.text }),
        onClick: !d.held && k.key ? () => go({ screen: 'graph', key: k.key! }) : undefined,
      }))}
    />
  )
}
