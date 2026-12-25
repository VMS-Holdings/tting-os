// 내 역할 만들기 · 이름 바꾸기 창
import { Button, Dialog, DialogContent, Field, Input, Textarea, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { ArgsOf } from '../../api'
import type { RoleSetting, WorkDesign } from '../../api-types'
import { useT } from '../../i18n'
import { isBuiltinRole, roleLabel } from '../../parts/roles'

const EXAMPLE = 'reviewer'
const NAME = /^[a-z][a-z0-9-]{1,30}$/

/** `role` 을 주면 그 역할의 이름만 바꾼다 */
export function RoleDialog({ roles, role, save, onClose }: { roles: RoleSetting[]; role: RoleSetting | null; save: (a: ArgsOf<'agents.save_role'>) => Promise<WorkDesign | undefined>; onClose: () => void }) {
  const t = useT()
  const [name, setName] = React.useState(role?.name ?? '')
  const [title, setTitle] = React.useState(role?.title ?? '')
  const [rules, setRules] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const problem = role || !name ? null : !NAME.test(name) ? t('roles.name_bad') : isBuiltinRole(name) || roles.some((r) => r.name === name) ? t('roles.name_taken') : null
  const valid = role ? !!title.trim() : !!name && !problem && !!rules.trim()
  const submit = async () => {
    setBusy(true)
    const next = await save({ name, title: title.trim(), ...(role ? {} : { rules: rules.trim() }) })
    setBusy(false)
    if (!next) return
    toast(t('roles.saved', { title: roleLabel(name, next.roles) }), { level: 'ok' })
    onClose()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t(role ? 'roles.rename' : 'roles.new')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid || busy} onClick={() => void submit()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('roles.name')} htmlFor="role-name" hint={role || problem ? undefined : t('roles.name_hint')} error={problem ?? undefined}>
              <Input id="role-name" className="font-mono" value={name} disabled={!!role} onChange={(e) => setName(e.target.value.trim())} placeholder={EXAMPLE} />
            </Field>
            <Field label={t('roles.display_name')} htmlFor="role-title">
              <Input id="role-title" value={title} onChange={(e) => setTitle(e.target.value)} placeholder={name || undefined} />
            </Field>
          </div>
          {role ? null : (
            <Field label={t('roles.rules')} hint={t('roles.rules_hint')} htmlFor="role-rules">
              <Textarea id="role-rules" rows={6} value={rules} onChange={(e) => setRules(e.target.value)} />
            </Field>
          )}
        </div>
      </DialogContent>
    </Dialog>
  )
}
