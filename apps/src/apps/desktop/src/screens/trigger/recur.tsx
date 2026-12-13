// 반복 주기 입력 · 글로 보이기. weekly 는 화면이 내 시간대, 저장은 UTC. cron 은 서울 시각 그대로.
import { FilterChip, Field, Input, Segmented, WeekdayPicker } from '@tting-os/ui'
import type { Recur } from '../../api-types'
import { hhmm, type MsgKey, shortDate, t, useT } from '../../i18n'
import { fmtMinute, parseMinute, toLocal, toUtc } from './time'

export const EVERY_MIN = 5
export const EVERY_MAX = 7 * 24 * 60
const EVERY_PRESETS = [15, 30, 60, 120]
const WORKDAYS = [1, 2, 3, 4, 5]
const WEEKDAY: MsgKey[] = ['trigger.wd0', 'trigger.wd1', 'trigger.wd2', 'trigger.wd3', 'trigger.wd4', 'trigger.wd5', 'trigger.wd6']

/** 입력 중인 주기 (내 시간대) */
export interface RecurDraft {
  kind: Recur['kind']
  weekdays: number[]
  time: string
  minutes: string
  expr: string
}

export const weekdayLabels = () => WEEKDAY.map((k) => t(k))

export function draftOf(r: Recur | undefined): RecurDraft {
  const base: RecurDraft = { kind: 'weekly', weekdays: WORKDAYS, time: fmtMinute(9 * 60), minutes: '60', expr: '0 9 * * 1-5' }
  if (!r) return base
  if (r.kind === 'weekly') {
    const local = toLocal(r.weekdays, r.at_minute)
    return { ...base, weekdays: local.weekdays, time: fmtMinute(local.minute) }
  }
  if (r.kind === 'every') return { ...base, kind: 'every', minutes: String(r.minutes) }
  return { ...base, kind: 'cron', expr: r.expr }
}

export const cronOk = (expr: string) => expr.trim().split(/\s+/).length === 5

/** 저장할 주기. 아직 덜 채웠으면 null */
export function recurOf(d: RecurDraft): Recur | null {
  if (d.kind === 'weekly') {
    const minute = parseMinute(d.time)
    if (minute === null || !d.weekdays.length) return null
    const u = toUtc(d.weekdays, minute)
    return { kind: 'weekly', weekdays: u.weekdays, at_minute: u.at_minute }
  }
  if (d.kind === 'every') {
    const n = Number(d.minutes)
    return Number.isInteger(n) && n >= EVERY_MIN && n <= EVERY_MAX ? { kind: 'every', minutes: n } : null
  }
  const expr = d.expr.trim().replace(/\s+/g, ' ')
  return cronOk(expr) ? { kind: 'cron', expr } : null
}

function daysLabel(days: number[]): string {
  const s = [...days].sort().join(',')
  if (s === '0,1,2,3,4,5,6') return t('trigger.weekdays_all')
  if (s === WORKDAYS.join(',')) return t('trigger.weekdays_work')
  if (s === '0,6') return t('trigger.weekdays_weekend')
  return [1, 2, 3, 4, 5, 6, 0]
    .filter((d) => days.includes(d))
    .map((d) => t(WEEKDAY[d]!))
    .join('·')
}

/** 「평일 09:30」 · 「60분마다」 · 「cron 0 9 * * 1-5」 */
export function recurLabel(r: Recur): string {
  if (r.kind === 'weekly') {
    const local = toLocal(r.weekdays, r.at_minute)
    return t('trigger.every', { days: daysLabel(local.weekdays), time: fmtMinute(local.minute) })
  }
  if (r.kind === 'every') return r.minutes % 60 === 0 ? t('trigger.every_hours_label', { n: r.minutes / 60 }) : t('trigger.every_label', { n: r.minutes })
  return t('trigger.cron_label', { expr: r.expr })
}

/** 「다음 12/15 09:30」 */
export const nextLabel = (iso: string | null) => (iso ? t('trigger.next_at', { when: `${shortDate(iso)} ${hhmm(iso)}` }) : null)

export function RecurField({ value, onChange, idPrefix }: { value: RecurDraft; onChange: (d: RecurDraft) => void; idPrefix: string }) {
  const t = useT()
  const set = (p: Partial<RecurDraft>) => onChange({ ...value, ...p })
  const minutes = Number(value.minutes)
  const everyBad = value.kind === 'every' && !(Number.isInteger(minutes) && minutes >= EVERY_MIN && minutes <= EVERY_MAX)
  const cronBad = value.kind === 'cron' && !!value.expr.trim() && !cronOk(value.expr)
  return (
    <div className="flex flex-col gap-3">
      <Field label={t('trigger.recur')}>
        <Segmented<Recur['kind']>
          className="self-start"
          aria-label={t('trigger.recur')}
          value={value.kind}
          onChange={(kind) => set({ kind })}
          options={(['weekly', 'every', 'cron'] as const).map((k) => ({ value: k, label: t(`trigger.recur_${k}`) }))}
        />
      </Field>
      {value.kind === 'weekly' ? (
        <div className="flex flex-wrap items-start gap-4">
          <Field label={t('trigger.weekdays')}>
            <WeekdayPicker value={value.weekdays} onChange={(weekdays) => set({ weekdays })} labels={weekdayLabels()} aria-label={t('trigger.weekdays')} />
          </Field>
          <Field label={t('trigger.time')} htmlFor={`${idPrefix}-time`} hint={t('trigger.time_hint')}>
            <Input id={`${idPrefix}-time`} type="time" className="w-32" value={value.time} onChange={(e) => set({ time: e.target.value })} />
          </Field>
        </div>
      ) : value.kind === 'every' ? (
        <Field label={t('trigger.every_minutes')} htmlFor={`${idPrefix}-every`} hint={everyBad ? undefined : t('trigger.every_hint')} error={everyBad ? t('trigger.every_hint') : undefined}>
          <div className="flex flex-wrap items-center gap-2">
            <Input
              id={`${idPrefix}-every`}
              type="number"
              inputMode="numeric"
              min={EVERY_MIN}
              max={EVERY_MAX}
              className="w-28"
              value={value.minutes}
              onChange={(e) => set({ minutes: e.target.value })}
            />
            {EVERY_PRESETS.map((n) => (
              <FilterChip key={n} active={minutes === n} onClick={() => set({ minutes: String(n) })}>
                {n % 60 === 0 ? t('trigger.every_hours_label', { n: n / 60 }) : t('trigger.every_label', { n })}
              </FilterChip>
            ))}
          </div>
        </Field>
      ) : (
        <Field label={t('trigger.cron_expr')} htmlFor={`${idPrefix}-cron`} hint={cronBad ? undefined : t('trigger.cron_hint')} error={cronBad ? t('trigger.cron_invalid') : undefined}>
          <Input id={`${idPrefix}-cron`} className="w-60 font-mono" value={value.expr} onChange={(e) => set({ expr: e.target.value })} placeholder="0 9 * * 1-5" />
        </Field>
      )}
    </div>
  )
}
