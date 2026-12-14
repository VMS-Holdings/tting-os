// settings.get 을 한 곳에서 들고 화면 언어 · 테마를 거기에 맞춘다. 설정 값 바꾸기는 useSetter 하나로.
import * as React from 'react'
import type { SettingsView } from '../../api-types'
import { setLang } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { setTheme } from '../../shell/theme'

interface Ctx {
  data: SettingsView | undefined
  error: string | null
  reload: () => void
}

const SettingsCtx = React.createContext<Ctx>({ data: undefined, error: null, reload: () => {} })

export function SettingsProvider({ children }: { children: React.ReactNode }) {
  const { data, error, reload } = useLatest('settings.get', {}, { scopes: ['settings', 'secrets'] })
  React.useEffect(() => {
    if (!data) return
    setLang(data.language)
    setTheme(data.theme)
  }, [data])
  const value = React.useMemo(() => ({ data, error, reload }), [data, error, reload])
  return <SettingsCtx.Provider value={value}>{children}</SettingsCtx.Provider>
}

export function useSettings(): Ctx {
  return React.useContext(SettingsCtx)
}

/** `settings.set` 한 번 + 다시 읽기. 실패하면 act 가 토스트를 띄우고 undefined */
export function useSetter() {
  const { data, reload } = useSettings()
  const [busy, setBusy] = React.useState(false)
  const set = async (path: string, value: unknown) => {
    if (!data) return undefined
    setBusy(true)
    const r = await act('settings.set', { path, value, revision: data.revision })
    setBusy(false)
    if (r) reload()
    return r
  }
  return { data, busy, set }
}
