// 「할 일로」: 메일 · 노트에서 온 제목을 채운 새 할 일 입력 창. 확인하고 Enter 로 만든다.
import { Dialog, DialogContent, toast } from '@tting-os/ui'
import * as React from 'react'
import type { Item, TaskDraft, TaskFrom } from '../api-types'
import { useT } from '../i18n'
import { TaskComposer } from '../screens/today/TaskComposer'
import { act } from '../shell/data'
import { go, taskRoute } from '../shell/nav'

/** 만든 할 일을 알리고, 누르면 그 방으로 간다 */
export function toastMade(items: Item[], t: ReturnType<typeof useT>): void {
  const first = items[0]
  if (!first) return
  const text = items.length === 1 ? t('tasks.created', { title: first.title ?? first.ref }) : t('tasks.created_many', { n: items.length })
  toast(text, { level: 'ok', onClick: () => go(taskRoute(first.ref)) })
}

/** 받은 메모 · 메일 · 노트가 같이 쓰는 길 */
export async function toTask(from: TaskFrom, tasks?: TaskDraft[]): Promise<Item[] | undefined> {
  return (await act('app.to_task', { from, ...(tasks ? { tasks } : {}) }))?.items
}

export function ToTaskDialog({
  from,
  title,
  body,
  about,
  onClose,
}: {
  from: TaskFrom
  title: string
  /** 할 일 본문에 넣을 글 (없으면 서버가 원문 본문을 쓴다) */
  body?: string
  /** 입력칸 위에 보이는 원문 한 줄 (보낸 사람 · 페이지 이름) */
  about?: React.ReactNode
  onClose: () => void
}) {
  const t = useT()
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent title={t('tasks.to_task')} closeLabel={t('common.close')} data-testid="to-task-dialog">
        {about ? (
          <p data-testid="to-task-about" className="mb-2 truncate text-meta text-ink2">
            {about}
          </p>
        ) : null}
        <TaskComposer
          dialog
          autoFocus
          initialTitle={title}
          create={async (d) => (await toTask(from, [{ ...d, ...(body ? { body } : {}) }]))?.[0]}
          onCreated={(item, opened) => {
            onClose()
            if (!opened) toastMade([item], t)
          }}
        />
      </DialogContent>
    </Dialog>
  )
}
