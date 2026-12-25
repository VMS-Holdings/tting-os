// 역할에 스킬 넣기: 다른 역할의 스킬 · 이 컴퓨터에 있는 내 스킬 · 새로 만들기
import { Badge, Button, Dialog, DialogContent, EmptyState, Field, Input, Tabs, TabsContent, TabsList, TabsTrigger, Textarea, toast } from '@tting-task-manager/ui'
import { Search } from 'lucide-react'
import * as React from 'react'
import type { ArgsOf } from '../../api'
import type { RoleSkill, WorkDesign } from '../../api-types'
import { useT } from '../../i18n'
import { skillAbout } from '../../parts/roles'
import { act } from '../../shell/data'
import { PAGE, roleSkillKey } from './model'
import { ListBox, MoreButton } from './parts'

/** 보관함 · 내 디렉토리 · CLI 에 있는 스킬 */
export interface KeptSkill {
  key: string
  name: string
  description: string
  place: string
}

interface Row {
  id: string
  name: string
  about: string
  place?: string
}

const NAME = /^[a-z0-9][a-z0-9-]{0,63}$/

export function AddSkillDialog({ role, label, skills, kept, save, onOpen, onClose }: { role: string; label: string; skills: RoleSkill[]; kept: KeptSkill[]; save: (a: ArgsOf<'agents.save_role'>) => Promise<WorkDesign | undefined>; onOpen: (key: string) => void; onClose: () => void }) {
  const t = useT()
  const [name, setName] = React.useState('')
  const [about, setAbout] = React.useState('')
  const [busy, setBusy] = React.useState<string | null>(null)
  const added = (skill: string) => toast(t('roles.added', { skill, role: label }), { level: 'ok' })
  const run = async (id: string, job: () => Promise<string | undefined>) => {
    setBusy(id)
    const skill = await job()
    setBusy(null)
    if (skill) added(skill)
    return skill
  }
  const put = (skill: string) => run(skill, async () => ((await save({ name: role, skills: { [skill]: true } })) ? skill : undefined))
  const bring = (key: string) => run(key, async () => (await act('role_skills.import', { key, role }))?.name)
  const create = async () => {
    const made = await run('new', async () => (await act('role_skills.create', { name, description: about.trim(), role }))?.name)
    if (!made) return
    onClose()
    onOpen(roleSkillKey(made))
  }
  const wrong = !!name && !NAME.test(name)
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent width="lg" title={t('roles.add_skill_title', { role: label })} closeLabel={t('common.close')}>
        <Tabs defaultValue={skills.length ? 'roles' : 'mine'} className="flex flex-col gap-3">
          <TabsList aria-label={t('roles.add_skill')}>
            <TabsTrigger value="roles">{t('roles.from_roles')}</TabsTrigger>
            <TabsTrigger value="mine">{t('roles.from_mine')}</TabsTrigger>
            <TabsTrigger value="new">{t('roles.write_new')}</TabsTrigger>
          </TabsList>
          <TabsContent value="roles">
            <Choices rows={skills.map((s) => ({ id: s.name, name: s.name, about: skillAbout(s) }))} busy={busy} onAdd={(id) => void put(id)} />
          </TabsContent>
          <TabsContent value="mine" className="flex flex-col gap-3">
            <p className="text-meta text-ink2">{t('roles.from_mine_hint')}</p>
            <Choices rows={kept.map((k) => ({ id: k.key, name: k.name, about: k.description, place: k.place }))} busy={busy} onAdd={(id) => void bring(id)} />
          </TabsContent>
          <TabsContent value="new">
            <form
              className="flex flex-col gap-3"
              onSubmit={(e) => {
                e.preventDefault()
                void create()
              }}
            >
              <Field label={t('roles.name')} htmlFor="skill-name" hint={wrong ? undefined : t('roles.new_name_hint')} error={wrong ? t('roles.name_bad') : undefined}>
                <Input id="skill-name" className="font-mono" value={name} onChange={(e) => setName(e.target.value.trim())} spellCheck={false} />
              </Field>
              <Field label={t('roles.new_about')} htmlFor="skill-about" hint={t('roles.new_about_hint')}>
                <Textarea id="skill-about" rows={3} value={about} onChange={(e) => setAbout(e.target.value)} />
              </Field>
              <div className="flex justify-end">
                <Button type="submit" variant="primary" disabled={!!busy || !name || wrong || !about.trim()}>
                  {t('roles.create')}
                </Button>
              </div>
            </form>
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  )
}

function Choices({ rows, busy, onAdd }: { rows: Row[]; busy: string | null; onAdd: (id: string) => void }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const [limit, setLimit] = React.useState(PAGE)
  const word = q.trim().toLowerCase()
  const found = rows.filter((r) => !word || [r.name, r.about, r.place ?? ''].some((x) => x.toLowerCase().includes(word)))
  if (!rows.length) return <EmptyState compact title={t('roles.nothing_to_add')} />
  return (
    <div className="flex flex-col gap-2">
      <Input size="sm" icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('skillhub.search')} aria-label={t('skillhub.search')} />
      {found.length ? (
        <ListBox>
          {found.slice(0, limit).map((r) => (
            <div key={r.id} data-choice={r.id} className="flex items-center gap-3 px-3 py-2">
              <div className="min-w-0 flex-1">
                <div className="flex min-w-0 items-center gap-1.5">
                  <span className="truncate text-sub font-medium text-ink">{r.name}</span>
                  {r.place ? <Badge className="min-w-0 truncate">{r.place}</Badge> : null}
                </div>
                <p className="mt-0.5 line-clamp-2 text-meta text-ink2">{r.about || t('skillhub.no_description')}</p>
              </div>
              <Button size="sm" disabled={!!busy} onClick={() => onAdd(r.id)}>
                {t('common.add')}
              </Button>
            </div>
          ))}
        </ListBox>
      ) : (
        <EmptyState compact title={t('skillhub.filter_empty')} />
      )}
      <MoreButton left={found.length - limit} onMore={() => setLimit(limit + PAGE)} />
    </div>
  )
}
