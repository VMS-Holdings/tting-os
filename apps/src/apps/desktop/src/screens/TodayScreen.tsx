import { EmptyState, PageHeader } from '@tting-os/ui'
import { Sun } from 'lucide-react'
import { useT } from '../i18n'

export function TodayScreen() {
  const t = useT()
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PageHeader title={t('shell.today.title')} className="drag" />
      <div className="flex flex-1 items-center justify-center">
        <EmptyState icon={<Sun />} title={t('shell.today.empty_title')} description={t('shell.today.empty_body')} />
      </div>
    </div>
  )
}
